#!/usr/bin/env bash
set -euo pipefail
DEV="${1:-eth0}"
sudo tc qdisc add dev "$DEV" root netem delay 30ms 10ms loss 1%
echo "netem applied on $DEV — remove with: sudo tc qdisc del dev $DEV root"
