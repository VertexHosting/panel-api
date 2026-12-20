<?php

declare(strict_types=1);

namespace Box\Mod\Servicevpanel;

use Box\Mod\Client\Entity\Client;
use Box\Mod\Order\Entity\Order;
use Box\Mod\Product\Entity\Product;
use Doctrine\DBAL\Connection;
use FOSSBilling\InformationException;
use FOSSBilling\InjectionAwareInterface;
use Pimple\Container;

require_once __DIR__ . '/Panel.php';
require_once __DIR__ . '/Plan.php';

final class Service implements InjectionAwareInterface
{
    private Container $di;
    private Connection $db;

    public function setDi(Container $di): void
    {
        $this->di = $di;
        $this->db = $di['dbal'];
    }

    public function install(): bool
    {
        if (!extension_loaded('curl')) {
            throw new InformationException('The vPanel module requires PHP cURL.');
        }
        $this->db->executeStatement(<<<'SQL'
            CREATE TABLE IF NOT EXISTS service_vpanel (
                id BIGINT UNSIGNED AUTO_INCREMENT PRIMARY KEY,
                order_id BIGINT UNSIGNED NOT NULL UNIQUE,
                client_id BIGINT UNSIGNED NOT NULL,
                product_id BIGINT UNSIGNED NOT NULL,
                endpoint VARCHAR(512) NOT NULL,
                plan TEXT NOT NULL,
                user_id VARCHAR(19) NULL,
                instance_id VARCHAR(19) NULL UNIQUE,
                state VARCHAR(24) NOT NULL DEFAULT 'new',
                created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
                updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
                INDEX pending (state, updated_at)
            ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
            SQL);

        return true;
    }

    public function uninstall(): bool
    {
        // Preserve the order mappings across reinstalls.
        return true;
    }

    public function clientSettableConfigKeys(): array
    {
        return ['period', 'quantity'];
    }

    public function validateOrderData(array $config, Product $product): void
    {
        if ((string) ($config['quantity'] ?? 1) !== '1') {
            throw new InformationException('Order one vPanel instance at a time.');
        }
        Plan::read($product->getConfig());
    }

    // FOSSBilling calls create before it stores service_id. Only reserve a local row here.
    public function create(\Model_ClientOrder $order, $service = null): object
    {
        $product = $this->di['mod_service']('product')->findProductById((int) $order->product_id);
        if ($product->getType() !== 'vpanel') {
            throw new InformationException('Invalid vPanel product.');
        }
        if ((int) ($order->quantity ?? 1) !== 1) {
            throw new InformationException('Order one vPanel instance at a time.');
        }
        $panel = new Panel();
        Panel::webUrl();
        $plan = Plan::read($product->getConfig());
        $this->db->executeStatement(
            'INSERT INTO service_vpanel (order_id, client_id, product_id, endpoint, plan)
             VALUES (?, ?, ?, ?, ?) ON DUPLICATE KEY UPDATE id = id',
            [(int) $order->id, (int) $order->client_id, (int) $order->product_id,
                $panel->endpoint(), json_encode($plan, JSON_THROW_ON_ERROR)]
        );

        return (object) $this->row($order);
    }

    public function activate(\Model_ClientOrder $order, $service = null): bool
    {
        return $this->locked($order, function (array $row, Panel $panel) use ($order): void {
            if ($row['state'] === 'active') {
                $this->ownedInstance($panel, $row);

                return;
            }
            if (!in_array($row['state'], ['new', 'queued', 'billing', 'waiting', 'assigning'], true)) {
                throw new InformationException('Check the existing vPanel deployment before retrying activation.');
            }
            $client = $this->di['em']->find(Client::class, (int) $row['client_id']);
            if (!$client || $client->getStatus() !== Client::ACTIVE) {
                throw new InformationException('Activate the billing account before provisioning.');
            }
            if (!$client->getEmailApproved()) {
                if ($row['instance_id'] === null) {
                    $this->save($row, 'billing');
                }
                throw new InformationException('Verify the billing email address before provisioning.');
            }
            // Checkout can still roll back the order and its mapping. Wait for the commit.
            if ($this->db->isTransactionActive()) {
                if ($row['state'] === 'new') {
                    $this->save($row, 'queued');
                }
                throw new InformationException('vPanel activation is queued for the billing cron after checkout.');
            }
            // Leave the retry queue before calling vPanel. Only expected waits can rejoin it.
            if (in_array($row['state'], ['queued', 'billing', 'waiting'], true)) {
                $this->save($row, 'new');
            }
            $owner = $this->verifiedOwner($panel, $row, $client);
            if ($row['instance_id'] === null) {
                $plan = json_decode($row['plan'], true, 32, JSON_THROW_ON_ERROR);
                $plan['instance']['name'] = 'Order-' . (int) $order->id;
                $this->save($row, 'new', ['user_id' => $owner]);
                $panel->checkPlacement($plan['instance']);

                // Even a conflict can occur after vNode has created the guest.
                $this->save($row, 'creating');
                $id = $panel->provision($plan);
                $this->save($row, 'assigning', ['instance_id' => $id]);
            }

            // A previous attempt may already have assigned this exact instance.
            $current = $panel->instance($row['instance_id']);
            if ($current['workspace_id'] !== null || $current['suspended']
                || !in_array($current['admin']['owner_id'], [null, $owner], true)) {
                throw new InformationException('Check the vPanel instance owner and suspension before activation.');
            }
            if ($current['admin']['owner_id'] === null) {
                $panel->assign($row['instance_id'], $owner);
            }
            $this->save($row, 'active');
        });
    }

    private function verifiedOwner(Panel $panel, array &$row, Client $client): string
    {
        $email = trim((string) $client->getEmail());
        if (!filter_var($email, FILTER_VALIDATE_EMAIL)) {
            throw new InformationException('Check the billing account email address.');
        }
        $user = $panel->account($email);
        if ($user === null) {
            if ($row['user_id'] !== null || Panel::setting('VPANEL_INVITE_USERS') !== '1') {
                throw new InformationException('A vPanel account with the verified billing email is required.');
            }
            $name = trim($client->getFirstName() . ' ' . $client->getLastName());
            $id = $panel->invite($email, $name);
        } else {
            $id = Panel::id($user['id'] ?? null);
            if (($row['user_id'] !== null && $row['user_id'] !== $id)
                || !array_key_exists('acc_disabled_at', $user) || $user['acc_disabled_at'] !== null) {
                throw new InformationException('The linked vPanel account changed or was disabled.');
            }
            if (!empty($user['email_verified_at']) && ($user['needs_setup'] ?? true) === false) {
                return $id;
            }
        }

        if ($row['instance_id'] === null) {
            $this->save($row, 'waiting', ['user_id' => $id]);
        }
        throw new InformationException('Waiting for email verification in vPanel. Activation will resume on the billing cron.');
    }

    public static function onAfterClientOrderCreate(\Box_Event $event): void
    {
        $clientId = (int) ($event->getParameters()['client_id'] ?? 0);
        if ($clientId <= 0) {
            return;
        }
        $di = $event->getDi();
        try {
            // A cart can contain multiple services, but the event only gives the main order ID.
            self::markDeferredOrdersPending($di['dbal'], $clientId);
        } catch (\Throwable) {
            // Checkout has committed. Let cron reconcile the display status on its next run.
            $di['logger']->info('Could not refresh pending vPanel orders for client #%s.', $clientId);
        }
    }

    private static function markDeferredOrdersPending(Connection $db, ?int $clientId = null): void
    {
        // FOSSBilling treats any successful activate() as live and any exception as failed.
        // Restore pending setup after it handles a deferral, preserving real deployment errors.
        $db->executeStatement(<<<'SQL'
            UPDATE client_order o JOIN service_vpanel s ON s.order_id = o.id AND s.id = o.service_id
            SET o.status = 'pending_setup', o.updated_at = NOW()
            WHERE o.service_type = 'vpanel' AND o.status = 'failed_setup' AND o.unpaid_invoice_id IS NULL
              AND o.client_id = s.client_id AND o.product_id = s.product_id AND s.instance_id IS NULL
              AND s.state IN ('queued', 'billing', 'waiting') AND (? IS NULL OR o.client_id = ?)
            SQL, [$clientId, $clientId]);
    }

    public static function onAfterAdminCronRun(\Box_Event $event): void
    {
        $di = $event->getDi();
        $db = $di['dbal'];
        $pending = $db->fetchAllAssociative(<<<'SQL'
            SELECT s.id, s.order_id, s.user_id, s.endpoint, s.state
            FROM service_vpanel s JOIN client_order o ON o.id = s.order_id AND o.service_id = s.id
            JOIN client c ON c.id = s.client_id AND c.status = 'active' AND c.email_approved = 1
            WHERE s.state IN ('queued', 'billing', 'waiting') AND s.instance_id IS NULL
              AND o.service_type = 'vpanel' AND o.status IN ('pending_setup', 'failed_setup')
              AND o.client_id = s.client_id AND o.product_id = s.product_id AND o.unpaid_invoice_id IS NULL
            ORDER BY s.updated_at, s.id LIMIT 10
            SQL);
        foreach ($pending as $row) {
            try {
                $db->executeStatement(
                    'UPDATE service_vpanel SET updated_at = NOW() WHERE id = ? AND state = ?',
                    [$row['id'], $row['state']]
                );
                $panel = new Panel();
                if ($panel->endpoint() !== $row['endpoint']
                    || ($row['state'] === 'waiting' && !$panel->isVerified($row['user_id']))) {
                    continue;
                }
                $orders = $di['mod_service']('order');
                $order = $orders->getOrderRepository()->find((int) $row['order_id']);
                if ($order && in_array($order->getStatus(), [Order::STATUS_PENDING_SETUP, Order::STATUS_FAILED_SETUP], true)) {
                    $orders->activateOrder($order);
                }
            } catch (\Throwable) {
                $di['logger']->info('Review vPanel activation for order #%s.', $row['order_id']);
            }
        }
        self::markDeferredOrdersPending($db);
    }

    public function suspend(\Model_ClientOrder $order, $service = null): bool
    {
        return $this->pause($order, 'suspended');
    }

    public function cancel(\Model_ClientOrder $order, $service = null): bool
    {
        return $this->pause($order, 'canceled');
    }

    public function delete(\Model_ClientOrder $order, $service = null): bool
    {
        // Order deletion must never silently erase a customer's data.
        return $this->pause($order, 'retired');
    }

    public function unsuspend(\Model_ClientOrder $order, $service = null): bool
    {
        return $this->resume($order, 'suspended');
    }

    public function uncancel(\Model_ClientOrder $order, $service = null): bool
    {
        return $this->resume($order, 'canceled');
    }

    public function renew(\Model_ClientOrder $order, $service = null): bool
    {
        // FOSSBilling can renew a suspended order without an unsuspend callback.
        return $this->resume($order, 'suspended');
    }

    private function pause(\Model_ClientOrder $order, string $next): bool
    {
        if (!$order->service_id && !$this->db->fetchOne('SELECT id FROM service_vpanel WHERE order_id = ?', [(int) $order->id])) {
            return true;
        }

        return $this->locked($order, function (array $row, Panel $panel) use ($next): void {
            if ($row['state'] === 'creating') {
                throw new InformationException('Resolve the unconfirmed vPanel creation first.');
            }
            if ($row['state'] === 'retired' || $row['state'] === $next) {
                return;
            }
            if ($row['instance_id'] !== null && !in_array($row['state'], ['suspended', 'canceled'], true)) {
                $instance = $this->ownedInstance($panel, $row, true);
                if ($instance['suspended'] && $row['state'] !== 'suspending') {
                    throw new InformationException('Already suspended outside billing. Review the instance in vPanel.');
                }
                $this->save($row, 'suspending');
                $panel->suspend($row['instance_id'], true);
            }
            $this->save($row, $next);
        });
    }

    private function resume(\Model_ClientOrder $order, string $expected): bool
    {
        return $this->locked($order, function (array $row, Panel $panel) use ($expected): void {
            if ($row['state'] === 'active') {
                return;
            }
            $partialStop = $expected === 'suspended' && $row['state'] === 'suspending';
            if (($row['state'] !== $expected && !$partialStop) || $row['instance_id'] === null) {
                throw new InformationException('Review the vPanel deployment before resuming this service.');
            }
            $instance = $this->ownedInstance($panel, $row);
            if ($instance['suspended']) {
                $panel->suspend($row['instance_id'], false);
            }
            $this->save($row, 'active');
        });
    }

    private function ownedInstance(Panel $panel, array $row, bool $allowUnassigned = false): array
    {
        $instance = $panel->instance($row['instance_id']);
        $owner = $instance['admin']['owner_id'];
        if ($instance['workspace_id'] !== null || ($owner !== $row['user_id']
            && !($allowUnassigned && $owner === null && in_array($row['state'], ['assigning', 'suspending'], true)))) {
            throw new InformationException('Instance ownership changed in vPanel. Review the billing link.');
        }

        return $instance;
    }

    private function row(\Model_ClientOrder $order): array
    {
        $row = $this->db->fetchAssociative('SELECT * FROM service_vpanel WHERE order_id = ?', [(int) $order->id]);
        if (!$row || (int) $row['client_id'] !== (int) $order->client_id || (int) $row['product_id'] !== (int) $order->product_id
            || ($order->service_id && (int) $order->service_id !== (int) $row['id'])) {
            throw new InformationException('The vPanel order mapping is missing or has changed.');
        }

        return $row;
    }

    private function locked(\Model_ClientOrder $order, callable $action): bool
    {
        $lock = 'service_vpanel_' . (int) $order->id;
        if ((int) $this->db->fetchOne('SELECT GET_LOCK(?, 0)', [$lock]) !== 1) {
            throw new InformationException('Another vPanel operation is running for this order.');
        }
        try {
            $row = $this->row($order);
            $panel = new Panel();
            if ($row['endpoint'] !== $panel->endpoint()) {
                throw new InformationException('The configured vPanel API URL changed. Check the original order mapping.');
            }
            $action($row, $panel);

            return true;
        } finally {
            $this->db->fetchOne('SELECT RELEASE_LOCK(?)', [$lock]);
        }
    }

    private function save(array &$row, string $state, array $changes = []): void
    {
        $changes['state'] = $state;
        $this->db->update('service_vpanel', $changes, ['id' => $row['id']]);
        $row = array_replace($row, $changes);
    }

    public function toApiArray(object $service): array
    {
        $id = $service->instance_id === null ? null : Panel::id((string) $service->instance_id);

        return [
            'id' => (int) $service->id,
            'state' => $service->state,
            'instance_id' => $id,
            'panel_url' => $id !== null ? Panel::webUrl() . '/instances/' . $id : null,
            'admin_url' => $id !== null ? Panel::webUrl() . '/admin/instances/' . $id : null,
        ];
    }
}
