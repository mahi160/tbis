#!/bin/sh
# Summarizes `bench:` lines from tbis logs run with TBIS_PLAYBACK_BENCH=1 (one case per
# file or stdin): per action, run count, median, min, max and spread of the time to the
# first presented frame, then stalls and dropped frames. p90 shows only from 20 runs.
# Usage: sh scripts/bench-summary.sh case.log [more.log ...]
set -eu

grep -ho 'bench: .*' "$@" | awk '
/ first frame / {
    for (i = 1; i <= NF; i++) if ($i == "frame") { ms[$2] = ms[$2] " " $(i + 1); break }
}
/ stall / { stalls++; stalled += $3 }
/ file end / {
    files++
    for (i = 1; i <= NF; i++) {
        if ($i == "vo") vo += $(i + 1)
        if ($i == "decoder") dec += $(i + 1)
    }
}
/ route / { sub(/^bench: route /, ""); route[$0]++ }
END {
    for (action in ms) {
        n = split(substr(ms[action], 2), v, " ")
        # insertion sort: run counts are small
        for (i = 2; i <= n; i++) {
            x = v[i] + 0
            for (j = i - 1; j >= 1 && v[j] + 0 > x; j--) v[j + 1] = v[j]
            v[j + 1] = x
        }
        median = n % 2 ? v[(n + 1) / 2] : (v[n / 2] + v[n / 2 + 1]) / 2
        line = sprintf("%-8s n=%d median %.1f ms min %.1f max %.1f spread %.1f", action, n, median, v[1], v[n], v[n] - v[1])
        if (n >= 20) line = line sprintf(" p90 %.1f", v[int(n * 0.9 + 0.999)])
        print line
    }
    for (r in route) printf "route    %s x%d\n", r, route[r]
    printf "files    %d | stalls %d total %.1f ms | dropped vo %d decoder %d\n", files, stalls, stalled, vo, dec
}'
