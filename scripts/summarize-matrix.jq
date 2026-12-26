# Compact, human-scale inventory from the full per-case manifest.
[.combinations[] | {
    target, mode, execution, total, passed, restricted,
    suites: [.suites[] | {
        suite, total, passed, restricted, inputs: ([.cases[].scenarios] | add),
        restricted_cases: [.cases[] | select(.status=="restricted") | {id, diagnostic}]
    }],
    applications: [.suites[] | select(.suite=="apps") | .cases | group_by(.id[:1])[] |
        {group:.[0].id[:1], total:length, passed:(map(select(.status=="passed")) | length),
         runs:([.[].scenarios] | add)}]
}]
