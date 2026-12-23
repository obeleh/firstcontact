#!/usr/bin/env bash
set -euo pipefail
umask 077
ulimit -c 0
export DOTNET_EnableHWIntrinsic=0 COMPlus_EnableHWIntrinsic=0 DOTNET_ReadyToRun=0 DOTNET_PROCESSOR_COUNT=2 DOTNET_gcServer=0 DOTNET_TieredCompilation=0
cd /work/runner2
chmod 700 /work/guard.sh
printf '%s\n' ACTIONS_RUNNER_HOOK_JOB_STARTED=/work/guard.sh DOTNET_TieredCompilation=0 DOTNET_EnableDiagnostics=0 >.env
IFS= read -r ACTIONS_RUNNER_INPUT_TOKEN || test -n "$ACTIONS_RUNNER_INPUT_TOKEN"
[[ $ACTIONS_RUNNER_INPUT_TOKEN =~ ^[A-Za-z0-9_-]{20,128}$ ]] || exit 1
export ACTIONS_RUNNER_INPUT_TOKEN
./config.sh --unattended --url https://github.com/obeleh/firstcontact --name "fc-linux-$(date +%s)" \
  --no-default-labels --labels fc-isolated-cross --ephemeral --disableupdate --work _work
unset ACTIONS_RUNNER_INPUT_TOKEN
grep -qx 'ACTIONS_RUNNER_HOOK_JOB_STARTED=/work/guard.sh' .env
exec ./run.sh </dev/null
