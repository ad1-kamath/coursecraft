<?php
// Test tooling for `cargo xtask lms-conformance` (stage `moodle`).
//
// Runs inside the Moodle container with the container's own PHP:
//   php /conformance/setup.php --package=/packages/zips/hello-scorm12.zip --name=hello-scorm12
// Makes sure the `conformance` course and the `learner` account exist, adds
// the package as a SCORM activity that opens straight into the player, and
// prints {"cmid": ..., "scormid": ...} as JSON.

define('CLI_SCRIPT', true);
require('/bitnami/moodle/config.php');
require_once($CFG->libdir . '/clilib.php');
require_once($CFG->dirroot . '/course/lib.php');
require_once($CFG->dirroot . '/course/modlib.php');
require_once($CFG->dirroot . '/user/lib.php');
require_once($CFG->dirroot . '/mod/scorm/lib.php');
require_once($CFG->dirroot . '/mod/scorm/locallib.php');

[$options] = cli_get_params(['package' => '', 'name' => '']);
if ($options['package'] === '' || $options['name'] === '' || !is_readable($options['package'])) {
    cli_error('usage: setup.php --package=<zip> --name=<activity name>');
}

$admin = get_admin();
\core\session\manager::set_user($admin);

$course = $DB->get_record('course', ['shortname' => 'conformance']);
if (!$course) {
    $course = create_course((object) [
        'fullname' => 'Conformance',
        'shortname' => 'conformance',
        'category' => $DB->get_field_sql('SELECT MIN(id) FROM {course_categories}'),
        'format' => 'topics',
        'numsections' => 1,
    ]);
}

$user = $DB->get_record('user', ['username' => 'learner', 'deleted' => 0]);
if (!$user) {
    $userid = user_create_user((object) [
        'username' => 'learner',
        'password' => 'Learner#12345',
        'firstname' => 'Conformance',
        'lastname' => 'Learner',
        'email' => 'learner@example.invalid',
        'auth' => 'manual',
        'confirmed' => 1,
        'mnethostid' => $CFG->mnet_localhost_id,
    ]);
    $user = $DB->get_record('user', ['id' => $userid]);
}
$manual = enrol_get_plugin('manual');
$instance = $DB->get_record('enrol', ['courseid' => $course->id, 'enrol' => 'manual'], '*', MUST_EXIST);
$student = $DB->get_record('role', ['shortname' => 'student'], '*', MUST_EXIST);
$manual->enrol_user($instance, $user->id, $student->id);

$fs = get_file_storage();
$draftid = file_get_unused_draft_itemid();
$fs->create_file_from_pathname([
    'contextid' => context_user::instance($admin->id)->id,
    'component' => 'user',
    'filearea' => 'draft',
    'itemid' => $draftid,
    'filepath' => '/',
    'filename' => basename($options['package']),
], $options['package']);

$info = (object) [
    'modulename' => 'scorm',
    'course' => $course->id,
    'section' => 0,
    'visible' => 1,
    'name' => $options['name'],
    'introeditor' => ['text' => '', 'format' => FORMAT_HTML, 'itemid' => 0],
    'scormtype' => SCORM_TYPE_LOCAL,
    'packagefile' => $draftid,
    'updatefreq' => SCORM_UPDATE_NEVER,
    'popup' => 0,
    'width' => 100,
    'height' => 800,
    'skipview' => SCORM_SKIPVIEW_ALWAYS,
    'hidebrowse' => 1,
    'displaycoursestructure' => 0,
    'hidetoc' => SCORM_TOC_DISABLED,
    'nav' => SCORM_NAV_DISABLED,
    'navpositionleft' => -100,
    'navpositiontop' => -100,
    'displayattemptstatus' => SCORM_DISPLAY_ATTEMPTSTATUS_NO,
    'maxattempt' => 0,
    'grademethod' => GRADEHIGHEST,
    'maxgrade' => 100,
    'whatgrade' => HIGHESTATTEMPT,
    'forcecompleted' => 0,
    'forcenewattempt' => SCORM_FORCEATTEMPT_NO,
    'lastattemptlock' => 0,
    'masteryoverride' => 1,
    'auto' => 0,
    'autocommit' => 0,
    'cmidnumber' => '',
    'completion' => 0,
];
$created = create_module($info);
echo json_encode(['cmid' => (int) $created->coursemodule, 'scormid' => (int) $created->instance]), "\n";
