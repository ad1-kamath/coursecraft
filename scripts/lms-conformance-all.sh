#!/bin/sh
# Runs every LMS conformance stage: scorm-again, lrsql, Moodle and ILIAS.
# Needs Docker and trunk. The first Moodle and ILIAS start installs them,
# which takes several minutes; the report lands in target/lms-conformance/.
# CI runs only the fast stage (`cargo xtask lms-conformance`).
# usage: scripts/lms-conformance-all.sh [--scenario <names>] [--keep] [--no-build]
set -eu
cd "$(dirname "$0")/.."
exec cargo xtask lms-conformance --all "$@"
