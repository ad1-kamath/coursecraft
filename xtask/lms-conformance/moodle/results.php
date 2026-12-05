<?php
// Test tooling for `cargo xtask lms-conformance` (stage `moodle`).
//
//   php /conformance/results.php --scormid=3
// Prints what Moodle stored for the `learner` account in that SCORM activity:
// {"attempts": n, "values": {"cmi.core.lesson_status": "passed", ...}, "grade": ...}
// Values come from the learner's latest attempt.

define('CLI_SCRIPT', true);
require('/bitnami/moodle/config.php');
require_once($CFG->libdir . '/clilib.php');
require_once($CFG->libdir . '/gradelib.php');

[$options] = cli_get_params(['scormid' => 0]);
$scormid = (int) $options['scormid'];
$user = $DB->get_record('user', ['username' => 'learner', 'deleted' => 0], '*', MUST_EXIST);

$attempts = $DB->get_records('scorm_attempt', ['scormid' => $scormid, 'userid' => $user->id], 'attempt DESC');
$values = [];
if ($attempts) {
    $latest = reset($attempts);
    $rows = $DB->get_records_sql(
        'SELECT v.id, e.element, v.value
           FROM {scorm_scoes_value} v
           JOIN {scorm_element} e ON e.id = v.elementid
          WHERE v.attemptid = ?
       ORDER BY v.id',
        [$latest->id]
    );
    foreach ($rows as $row) {
        $values[$row->element] = $row->value;
    }
}
$scorm = $DB->get_record('scorm', ['id' => $scormid], '*', MUST_EXIST);
$grades = grade_get_grades($scorm->course, 'mod', 'scorm', $scormid, $user->id);
$grade = null;
if (!empty($grades->items[0]->grades[$user->id])) {
    $grade = $grades->items[0]->grades[$user->id]->grade;
}
echo json_encode(['attempts' => count($attempts), 'values' => $values, 'grade' => $grade]), "\n";
