<?php
// Test tooling for `cargo xtask lms-conformance` (stage `ilias`).
//
// Runs inside the ILIAS container as the web server's user:
//   php /conformance/setup.php /packages/zips/hello-scorm12.zip hello-scorm12 scorm
// (the last argument is `scorm` for SCORM 1.2, `scorm2004` for SCORM 2004).
// Makes sure the `learner` account exists, adds the package as an online
// SCORM learning module in the repository root (the steps of
// ilObjSAHSLearningModuleGUI::uploadObject), and prints
// {"ref_id": ..., "obj_id": ...} as JSON.

declare(strict_types=1);

chdir('/var/www/html');
require_once './vendor/composer/vendor/autoload.php';

[$script, $package, $title, $sub_type] = array_pad($argv, 4, '');
if ($package === '' || $title === '' || !in_array($sub_type, ['scorm', 'scorm2004'], true) || !is_readable($package)) {
    fwrite(STDERR, "usage: setup.php <zip> <title> scorm|scorm2004\n");
    exit(2);
}

$cron = new ilCronStartUp('default', 'root');
$cron->authenticate();
// ILIAS resolves the web data directory ("./data") against the working
// directory; the web server runs in public/, so the package must land there.
chdir('/var/www/html/public');

// Learning progress is off in a fresh ILIAS, and without it ILIAS launches
// SCORM in no-credit mode (a 1.2 "passed" is stored as "completed" and the
// score is dropped). Turn it on the way an admin tracking SCORM would.
$DIC->settings()->set('enable_tracking', '1');
(new ilSetting('lm'))->set('scorm_lp_auto_activate', '1');
// This throwaway test instance has one scripted learner: no forced password
// change on first login (it would stop the browser at a settings page).
$DIC->settings()->set('ps_password_change_on_first_login_enabled', '0');

const LEARNER = 'learner';
const LEARNER_PASSWORD = 'Learner#12345';
const USER_ROLE = 4;   // the global "User" role
const REPOSITORY = 1;  // the repository root

if (!ilObjUser::_lookupId(LEARNER)) {
    $user = new ilObjUser();
    $user->setLogin(LEARNER);
    $user->setFirstname('Conformance');
    $user->setLastname('Learner');
    $user->setEmail('learner@example.invalid');
    $user->setPasswd(LEARNER_PASSWORD, ilObjUser::PASSWD_PLAIN);
    $user->setActive(true);
    $user->setTimeLimitUnlimited(true);
    $user->setAgreeDate(ilUtil::now());
    $user->create();
    $user->saveAsNew();
    $DIC->rbac()->admin()->assignUser(USER_ROLE, $user->getId());
}
// ILIAS asks for a new password on first login unless one was set before.
$user = new ilObjUser((int) ilObjUser::_lookupId(LEARNER));
if ($user->getLastPasswordChangeTS() === 0) {
    $user->setLastPasswordChangeTS(time());
    $user->update();
}

$module = $sub_type === 'scorm' ? new ilObjSCORMLearningModule() : new ilObjSCORM2004LearningModule();
$module->setTitle($title);
$module->setSubType($sub_type);
$module->setDescription('');
$module->create(true);
$module->createReference();
$module->putInTree(REPOSITORY);
$module->setPermissions(REPOSITORY);
$module->createDataDirectory();

$dir = $module->getDataDirectory();
$zip = new ZipArchive();
if ($zip->open($package) !== true || !$zip->extractTo($dir)) {
    fwrite(STDERR, "cannot unpack $package\n");
    exit(1);
}
$zip->close();
ilFileUtils::renameExecutables($dir);

$read_title = $module->readObject();
if ($read_title !== '') {
    ilObject::_writeTitle($module->getId(), $title);
}
$module->setLearningProgressSettingsAtUpload();
$module->setOfflineStatus(false);
$module->setOpenMode(0);
// Keep every part of the data model the course reports.
$module->setInteractions(true);
$module->setObjectives(true);
$module->update();

// Learners (the "User" role) may see and play it.
$ops = ilRbacReview::_getOperationIdsByName(['visible', 'read']);
$DIC->rbac()->admin()->grantPermission(USER_ROLE, $ops, $module->getRefId());

echo json_encode(['ref_id' => (int) $module->getRefId(), 'obj_id' => (int) $module->getId()]), "\n";
// No logout: the CLI process ends here, and logging out after output fails.
