#!/usr/bin/env bash
# Usage: run-in-env.sh ENV CMD...
# Runs CMD in the environment ENV printed by 'nix print-dev-env'.

env_file="$1"
shift
# The environment creates a temporary directory for a build and points these variables to it.
tmp_vars=(NIX_BUILD_TOP TMP TMPDIR TEMP TEMPDIR)
for var in "${tmp_vars[@]}"; do
	declare "saved_$var=${!var-}"
done
command=("$@")
set --
# shellcheck disable=SC1090
source "$env_file"
rmdir -- "$NIX_BUILD_TOP" 2>/dev/null
for var in "${tmp_vars[@]}"; do
	saved="saved_$var"
	if [[ -n "${!saved}" ]]; then export "$var=${!saved}"; else unset "$var"; fi
done
exec "${command[@]}"
