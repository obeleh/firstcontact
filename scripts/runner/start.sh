#!/usr/bin/env bash
# Run from a trusted checkout. Read a short-lived repository registration token on stdin.
set -euo pipefail
role=${1:-cross}
case "$role" in cross|server) ;; *) echo "Expected cross or server" >&2; exit 2 ;; esac
cd "$(dirname "$0")"
k() { ssh -o BatchMode=yes -o ServerAliveInterval=30 kubemaster.com sudo -n k3s kubectl -n firstcontact-build "$@"; }
node=$(k get node -o 'jsonpath={.items[0].status.addresses[0].address}' </dev/null)
[[ $node =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 1
# Never reuse a previous job's filesystem.
sed "s/NODE_IP/$node/" sandbox.yaml | k apply -f -
k create -f - <pod.yaml
trap 'k delete pod cross-check --wait=false </dev/null' EXIT
k wait --for=condition=Ready pod/cross-check --timeout=300s </dev/null
k exec -i cross-check -- bash -se <cache.sh
k exec -i cross-check -- bash -se -- "$role" <prepare.sh
k exec -i cross-check -- tee /work/guard.sh <guard.sh >/dev/null
k exec -i cross-check -- tee /work/register.sh <register.sh >/dev/null
k exec -i cross-check -- bash /work/register.sh "$role"
