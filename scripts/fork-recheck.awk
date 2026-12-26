# On Linux AArch64, the three entries are ".", ".." and the sole task.
# Require a fresh observation for every child, including after a stale read.
BEGIN {
    OFS="\t"
    if (observations) print "fork","transient_observations","task_dir_entries_before_fork"
    else print "time","read_entries","fork"
}
# A worker exit can split the traced call between its fd and its result.
/getdents64\(.*\/task>.*<unfinished / { pending[$1]=$0; next }
/<[.][.][.] getdents64 resumed>/ && ($1 in pending) {
    tid=$1
    $0=pending[tid] " " $0
    delete pending[tid]
}
/getdents64.*\/task>/ && /[1-9][0-9]* entries/ {
    for (i=1; i<=NF; i++) if ($i=="entries") {
        last=$(i-1)+0
        if (last>3 && (observations || /\(DELAYED\)/)) { transient++; seen++ }
        if (!observations) print $2,last,forks+1
    }
}
/clone\(child_stack=NULL/ && /SIGCHLD/ {
    if (last!=3) exit 1
    forks++
    if (observations) print forks,seen+0,last
    seen=0
    last=0
}
END {
    if (length(pending)) exit 1
    print forks+0,transient+0,last+0 > summary
}
