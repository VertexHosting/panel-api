<?php

declare(strict_types=1);

namespace Box\Mod\Servicevpanel;

use FOSSBilling\InformationException;

final class Plan
{
    /** Only values from the administrator's product configuration belong here. */
    public static function read(?string $json): array
    {
        $config = json_decode($json ?? '', true);
        if (!is_array($config)) {
            throw new InformationException('Configure the vPanel product before activation.');
        }

        $kind = $config['kind'] ?? 'container';
        $image = trim($config['image'] ?? '');
        if (!in_array($kind, ['container', 'virtual-machine'], true)
            || !preg_match('~^[A-Za-z0-9/._-]{1,128}$~D', $image)) {
            throw new InformationException('Choose a vPanel instance type and image.');
        }
        $network = ['automatic' => true];
        $ports = self::jsonField($config, 'ports', '[]');
        if (!is_array($ports) || count($ports) > 64) {
            throw new InformationException('Use a JSON list with up to 64 vPanel ports.');
        }
        $names = [];
        foreach ($ports as $port) {
            if (!$port instanceof \stdClass || !is_string($port->name ?? null)
                || !preg_match('/^[A-Za-z0-9][A-Za-z0-9_-]{0,47}$/D', $port->name)
                || !in_array($port->protocol ?? null, ['tcp', 'udp'], true)
                || !is_int($port->guest_port ?? null) || $port->guest_port < 1 || $port->guest_port > 65535
                || array_diff(array_keys((array) $port), ['name', 'protocol', 'guest_port', 'pool', 'public_port'])
                || (isset($port->pool) && !is_string($port->pool))
                || (isset($port->public_port) && (!is_int($port->public_port) || $port->public_port < 1 || $port->public_port > 65535))) {
                throw new InformationException('Check vPanel port names, protocols and port numbers.');
            }
            $key = strtoupper(str_replace('-', '_', $port->name));
            if (isset($names[$key])) {
                throw new InformationException('Choose unique vPanel port names.');
            }
            $names[$key] = true;
        }
        if ($ports) {
            $network['ports'] = $ports;
        }

        $instance = [
            'location_id' => Panel::id($config['location_id'] ?? null),
            'kind' => $kind,
            'image' => $image,
            'start' => true,
            'networking' => $network,
        ];
        foreach (['cpu', 'memory_mib', 'disk_mib'] as $field) {
            $number = filter_var($config[$field] ?? null, FILTER_VALIDATE_INT, [
                'options' => ['min_range' => 1, 'max_range' => 4294967295],
            ]);
            if ($number === false) {
                throw new InformationException('vPanel CPU, RAM and disk limits must be positive integers.');
            }
            $instance[$field] = $number;
        }
        if (!empty($config['architecture'])) {
            $instance['architecture'] = trim($config['architecture']);
        }

        $plan = ['instance' => $instance];
        $variables = self::jsonField($config, 'variables', '{}');
        if (!$variables instanceof \stdClass || array_filter((array) $variables, fn ($v) => !is_string($v))) {
            throw new InformationException('vPanel variables must be a JSON object with string values.');
        }
        $hash = strtolower(trim($config['blueprint_sha256'] ?? ''));
        if (trim($config['blueprint_id'] ?? '') !== '') {
            $plan['blueprint_id'] = Panel::id($config['blueprint_id']);
            if ($hash !== '') {
                if (!preg_match('/^[a-f0-9]{64}$/D', $hash)) {
                    throw new InformationException('Invalid blueprint SHA-256.');
                }
                $plan['blueprint_sha256'] = $hash;
            }
            if ((array) $variables) {
                $plan['variables'] = json_encode($variables, JSON_THROW_ON_ERROR);
            }
        } elseif ($hash !== '' || (array) $variables) {
            throw new InformationException('Select a blueprint before setting its hash or variables.');
        }

        return $plan;
    }

    private static function jsonField(array $config, string $key, string $default): mixed
    {
        try {
            $value = trim($config[$key] ?? '');

            return json_decode($value === '' ? $default : $value, false, 16, JSON_THROW_ON_ERROR);
        } catch (\JsonException) {
            throw new InformationException('Check the vPanel product JSON for ports and variables.');
        }
    }
}
