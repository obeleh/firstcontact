#!/usr/bin/env bash
# Safe pinned rollout helper for First Contact game server and lobby (#127).
# Usage: deploy/rollout.sh <commit-sha> [kubectl-context]
set -euo pipefail

TAG="${1:-$(git rev-parse HEAD)}"
CTX="${2:-kubemaster}"

if [[ ! "$TAG" =~ ^[0-9a-f]{40}$ ]]; then
  echo "error: expected full 40-char commit SHA, got '$TAG'" >&2
  exit 2
fi

echo "Rolling out First Contact commit $TAG to context '$CTX'..."
for manifest in deploy/30-deployment.yaml deploy/50-lobby.yaml; do
  sed -e "s/GAME_TAG/$TAG/g" -e "s/LOBBY_TAG/$TAG/g" "$manifest" \
    | kubectl --context "$CTX" apply --server-side -f -
done

kubectl --context "$CTX" -n firstcontact rollout status deployment/lobby --timeout=180s
kubectl --context "$CTX" -n firstcontact rollout status deployment/firstcontact --timeout=180s
echo "Rollout of $TAG complete."
