#!/bin/bash
set -e

# Provided by the devcontainer CLI when it runs `features test`.
source dev-container-features-test-lib

check "rosfix on PATH" command -v rosfix
check "rosfix runs" rosfix --version
check "rosfix lists its rules" bash -c "rosfix rules | grep -q P003"

reportResults
