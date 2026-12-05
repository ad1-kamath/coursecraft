<?php
// Test tooling for `cargo xtask lms-conformance` (stage `ilias`).
//
//   php /conformance/results.php <obj_id> scorm|scorm2004
// Prints what ILIAS stored for the `learner` account in that learning module,
// with SCORM 2004 columns mapped back to data model names:
// {"attempts": n, "values": {"cmi.completion_status": "completed", ...}}

declare(strict_types=1);

chdir('/var/www/html');
require_once './vendor/composer/vendor/autoload.php';

[$script, $obj_id, $sub_type] = array_pad($argv, 3, '');
$obj_id = (int) $obj_id;

$cron = new ilCronStartUp('default', 'root');
$cron->authenticate();
$db = $DIC->database();
$user_id = (int) ilObjUser::_lookupId('learner');

/** @return list<array<string, mixed>> */
function rows(ilDBInterface $db, string $sql, array $types, array $values): array
{
    $result = $db->queryF($sql, $types, $values);
    $rows = [];
    while ($row = $db->fetchAssoc($result)) {
        $rows[] = $row;
    }
    return $rows;
}

$values = [];
$put = static function (string $key, $value) use (&$values): void {
    if ($value !== null && $value !== '') {
        $values[$key] = (string) $value;
    }
};

if ($sub_type === 'scorm') {
    foreach (rows(
        $db,
        'SELECT lvalue, rvalue FROM scorm_tracking WHERE user_id = %s AND obj_id = %s',
        ['integer', 'integer'],
        [$user_id, $obj_id]
    ) as $row) {
        $put((string) $row['lvalue'], $row['rvalue']);
    }
} else {
    $nodes = rows(
        $db,
        'SELECT cmi_node.* FROM cmi_node
           JOIN cp_node ON cmi_node.cp_node_id = cp_node.cp_node_id
          WHERE cmi_node.user_id = %s AND cp_node.slm_id = %s
       ORDER BY cmi_node.cmi_node_id DESC',
        ['integer', 'integer'],
        [$user_id, $obj_id]
    );
    if ($nodes) {
        $node = $nodes[0];
        $columns = [
            'completion_status' => 'cmi.completion_status',
            'success_status' => 'cmi.success_status',
            'location' => 'cmi.location',
            'suspend_data' => 'cmi.suspend_data',
            'c_exit' => 'cmi.exit',
            'c_entry' => 'cmi.entry',
            'scaled' => 'cmi.score.scaled',
            'c_raw' => 'cmi.score.raw',
            'c_min' => 'cmi.score.min',
            'c_max' => 'cmi.score.max',
            'progress_measure' => 'cmi.progress_measure',
            'session_time' => 'cmi.session_time',
            'total_time' => 'cmi.total_time',
        ];
        foreach ($columns as $column => $key) {
            $put($key, $node[$column] ?? null);
        }
        // ILIAS keeps an interaction's objectives as node objectives, without
        // their interaction (cmi_interaction_id is NULL); list them here.
        foreach (rows(
            $db,
            'SELECT id FROM cmi_objective WHERE cmi_node_id = %s AND cmi_interaction_id IS NULL ORDER BY cmi_objective_id',
            ['integer'],
            [(int) $node['cmi_node_id']]
        ) as $k => $row) {
            $put("cmi.objectives.$k.id", $row['id']);
        }
        $interactions = rows(
            $db,
            'SELECT * FROM cmi_interaction WHERE cmi_node_id = %s ORDER BY cmi_interaction_id',
            ['integer'],
            [(int) $node['cmi_node_id']]
        );
        foreach ($interactions as $n => $interaction) {
            $prefix = "cmi.interactions.$n.";
            $put($prefix . 'id', $interaction['id']);
            $put($prefix . 'type', $interaction['c_type']);
            $put($prefix . 'result', $interaction['result']);
            $put($prefix . 'learner_response', $interaction['learner_response']);
            $put($prefix . 'description', $interaction['description']);
            $put($prefix . 'weighting', $interaction['weighting']);
            $put($prefix . 'latency', $interaction['latency']);
            $put($prefix . 'timestamp', $interaction['c_timestamp']);
            $id = (int) $interaction['cmi_interaction_id'];
            foreach (rows(
                $db,
                'SELECT pattern FROM cmi_correct_response WHERE cmi_interaction_id = %s ORDER BY cmi_correct_resp_id',
                ['integer'],
                [$id]
            ) as $k => $row) {
                $put($prefix . "correct_responses.$k.pattern", $row['pattern']);
            }
            foreach (rows(
                $db,
                'SELECT id FROM cmi_objective WHERE cmi_interaction_id = %s ORDER BY cmi_objective_id',
                ['integer'],
                [$id]
            ) as $k => $row) {
                $put($prefix . "objectives.$k.id", $row['id']);
            }
        }
    }
}

$attempts = rows(
    $db,
    'SELECT package_attempts FROM sahs_user WHERE obj_id = %s AND user_id = %s',
    ['integer', 'integer'],
    [$obj_id, $user_id]
);
echo json_encode([
    'attempts' => $attempts ? (int) $attempts[0]['package_attempts'] : 0,
    'values' => $values,
]), "\n";
// No logout: the CLI process ends here, and logging out after output fails.
