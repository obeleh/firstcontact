#!/usr/bin/env bash
set -euo pipefail
umask 077
ulimit -c 0
export DOTNET_EnableHWIntrinsic=0 COMPlus_EnableHWIntrinsic=0 DOTNET_ReadyToRun=1 DOTNET_PROCESSOR_COUNT=1 DOTNET_gcServer=0 DOTNET_TieredCompilation=1
cd /work/runner2
chmod 700 /work/guard.sh
printf '%s\n' ACTIONS_RUNNER_HOOK_JOB_STARTED=/work/guard.sh DOTNET_TieredCompilation=1 DOTNET_EnableDiagnostics=0 >.env
IFS= read -r ACTIONS_RUNNER_INPUT_TOKEN || test -n "$ACTIONS_RUNNER_INPUT_TOKEN"
[[ $ACTIONS_RUNNER_INPUT_TOKEN =~ ^[A-Za-z0-9_-]{20,128}$ ]] || exit 1
export ACTIONS_RUNNER_INPUT_TOKEN
./config.sh --unattended --url https://github.com/obeleh/firstcontact --name "fc-linux-$(date +%s)" \
  --no-default-labels --labels "fc-isolated-$1" --ephemeral --disableupdate --work _work
unset ACTIONS_RUNNER_INPUT_TOKEN
grep -qx 'ACTIONS_RUNNER_HOOK_JOB_STARTED=/work/guard.sh' .env
./run.sh </dev/null || status=$?
grep -hoE "exit code [0-9]+|return code [0-9]+" _diag/Runner*.log | tail -4 || true
exit "${status:-0}"
