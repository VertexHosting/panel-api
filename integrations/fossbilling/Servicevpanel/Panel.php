<?php

declare(strict_types=1);

namespace Box\Mod\Servicevpanel;

use FOSSBilling\InformationException;

final class Panel
{
    private readonly string $api;
    private readonly string $token;

    public function __construct()
    {
        $base = self::base('VPANEL_API_URL');
        $this->api = str_ends_with($base, '/v1') ? $base : $base . '/v1';
        $this->token = self::setting('VPANEL_API_KEY');
        if (!preg_match('/^vpa_[a-f0-9]{64}$/D', $this->token)) {
            throw new InformationException('Configure a panel-owned VPANEL_API_KEY in FOSSBilling.');
        }
    }

    // Docker cron jobs don't necessarily inherit the web process environment.
    // Keep the API URL and its token together, even if a secret is incomplete.
    public static function setting(string $key): string
    {
        static $settings;
        if ($settings === null) {
            $path = '/run/secrets/vpanel.json';
            $config = [];
            if (is_file($path)) {
                $config = json_decode((string) file_get_contents($path), true);
                if (!is_array($config) || !$config) {
                    throw new InformationException('Check the vPanel configuration in /run/secrets/vpanel.json.');
                }
            }
            $settings = $config;
        }
        $value = $settings ? ($settings[$key] ?? null) : getenv($key);

        return is_string($value) ? trim($value) : '';
    }

    private static function base(string $key): string
    {
        $url = rtrim(self::setting($key), '/');
        $parts = parse_url($url);
        if (!filter_var($url, FILTER_VALIDATE_URL) || ($parts['scheme'] ?? '') !== 'https'
            || isset($parts['user']) || isset($parts['pass']) || isset($parts['fragment']) || isset($parts['query'])) {
            throw new InformationException("Set $key to a valid HTTPS URL.");
        }

        return $url;
    }

    public function endpoint(): string
    {
        return $this->api;
    }

    public static function webUrl(): string
    {
        return self::base('VPANEL_URL');
    }

    public static function id(mixed $value): string
    {
        if (!is_string($value) || !preg_match('/^[1-9][0-9]{0,18}$/D', $value) || (string) (int) $value !== $value) {
            throw new InformationException('Expected a positive vPanel ID in decimal text.');
        }

        return $value;
    }

    public function account(string $email): ?array
    {
        $query = ['q' => $email, 'limit' => 100];
        do {
            $page = $this->request('GET', '/users?' . http_build_query($query));
            if (!is_array($page['users'] ?? null)) {
                throw new InformationException('Unexpected vPanel user list.');
            }
            foreach ($page['users'] as $user) {
                if (strcasecmp($user['email'] ?? '', $email) === 0) {
                    return $user;
                }
            }
            $cursor = $page['next_cursor'] ?? null;
            if ($cursor === null) {
                return null;
            }
            $before = self::id($cursor);
            if (isset($query['before']) && (int) $before >= (int) $query['before']) {
                throw new InformationException('Invalid vPanel user pagination.');
            }
            $query['before'] = $before;
        } while (true);
    }

    public function isVerified(string $id): bool
    {
        $user = $this->request('GET', '/users/' . self::id($id));

        return ($user['id'] ?? null) === $id && !empty($user['email_verified_at'])
            && ($user['needs_setup'] ?? true) === false && empty($user['acc_disabled_at']);
    }

    public function invite(string $email, string $name): string
    {
        $user = $this->request('POST', '/users', [
            'name' => mb_strlen($name) >= 3 ? mb_substr($name, 0, 200) : 'vPanel customer',
            'username' => 'client-' . bin2hex(random_bytes(6)),
            'email' => $email,
        ]);
        if (($user['email_queued'] ?? null) !== true) {
            throw new InformationException('Check the vPanel mail settings and resend the account setup email.');
        }

        return self::id($user['id'] ?? null);
    }

    public function checkPlacement(array $instance): void
    {
        // This read-only check can be retried even when the location is full.
        $proposal = $this->request('POST', '/instances/placement', $instance);
        self::id($proposal['vnode_id'] ?? null);
    }

    public function provision(array $plan): string
    {
        $multipart = isset($plan['blueprint_id']);
        if ($multipart) {
            $plan['instance'] = json_encode($plan['instance'], JSON_THROW_ON_ERROR);
        }
        $reply = $this->request('POST', '/instances', $multipart ? $plan : $plan['instance'], $multipart);

        return self::id($reply['id'] ?? null);
    }

    public function instance(string $id): array
    {
        $data = $this->request('GET', '/instances/' . self::id($id));
        if (($data['id'] ?? null) !== $id || !is_array($data['admin'] ?? null)
            || !array_key_exists('owner_id', $data['admin']) || !array_key_exists('workspace_id', $data)
            || !is_bool($data['suspended'] ?? null)) {
            throw new InformationException('Unexpected vPanel instance details.');
        }

        return $data;
    }

    public function assign(string $id, string $owner): void
    {
        $this->request('PUT', '/instances/' . self::id($id), ['owner_id' => self::id($owner)]);
    }

    public function suspend(string $id, bool $suspend): void
    {
        $this->request('POST', '/instances/' . self::id($id) . ($suspend ? '/suspend' : '/unsuspend'));
    }

    private function request(string $method, string $path, ?array $payload = null, bool $multipart = false): mixed
    {
        $ch = curl_init($this->api . $path);
        $headers = ['Authorization: Bearer ' . $this->token, 'Accept: application/json'];
        if ($payload !== null) {
            if (!$multipart) {
                $headers[] = 'Content-Type: application/json';
            }
            curl_setopt($ch, CURLOPT_POSTFIELDS, $multipart ? $payload : json_encode($payload, JSON_THROW_ON_ERROR));
        }
        curl_setopt_array($ch, [
            CURLOPT_CUSTOMREQUEST => $method,
            CURLOPT_HTTPHEADER => $headers,
            CURLOPT_FOLLOWLOCATION => false,
            CURLOPT_RETURNTRANSFER => true,
            CURLOPT_SSL_VERIFYPEER => true,
            CURLOPT_SSL_VERIFYHOST => 2,
            CURLOPT_CONNECTTIMEOUT => 5,
            CURLOPT_TIMEOUT => $method === 'GET' ? 15 : 150,
        ]);
        $body = curl_exec($ch);
        $status = curl_getinfo($ch, CURLINFO_RESPONSE_CODE);
        // FOSSBilling can put these errors in order history. Omit headers, emails and response bodies.
        $route = explode('?', $path, 2)[0];
        if ($body === false) {
            throw new InformationException("vPanel did not confirm $method $route. Check connectivity and TLS.");
        }
        if ($status < 200 || $status >= 300) {
            if ($status === 409 && $path === '/instances/placement') {
                throw new InformationException('No matching vNode is available. Check the location, capacity and ports, then retry activation.');
            }
            throw new InformationException("vPanel rejected $method $route (HTTP $status).", [], $status);
        }
        $response = json_decode($body, true, 64, JSON_BIGINT_AS_STRING);
        if (($response['status'] ?? null) !== $status || !array_key_exists('data', $response)) {
            throw new InformationException("Unexpected vPanel response to $method $route.");
        }

        return $response['data'];
    }
}
