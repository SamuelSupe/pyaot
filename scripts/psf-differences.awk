# Attach skip evidence to one-sided PASS events without changing counts.
# Inputs: oracle skip list, native skip list, compare-psf.sh by-test.tsv.
BEGIN {
    FS=OFS="\t"
    print "module","test_id","passing_side","passes","other_side_skip","related_skip_events","reason"
}
function remember(kind, id, message,    key) {
    key=side SUBSEP $1 SUBSEP kind SUBSEP id
    if(!count[key]++) reason[key]=message
    else if(reason[key]!=message) reason[key]="multiple reasons (see raw log)"
}
FILENAME==ARGV[1] || FILENAME==ARGV[2] {
    side=(FILENAME==ARGV[1] ? "oracle" : "native")
    if(NF!=3)exit 1
    remember("same_id",$2,$3)
    name=$2
    if(sub(/^setUpClass \(/,"",name)) {
        sub(/\)$/,"",name)
        remember("setUpClass",name,$3)
    } else if(sub(/ [(\[].*$/,"",name)) {
        remember("subtest",name,$3)
    }
    next
}
function emit(passing, other, passes,    base,kind,key,klass) {
    base=other SUBSEP $1 SUBSEP
    kind="same_id"
    key=base kind SUBSEP $2
    if(!(key in count)) {
        kind="subtest"
        key=base kind SUBSEP $2
    }
    if(!(key in count)) {
        kind="setUpClass"
        klass=$2
        sub(/\.[^.]+$/,"",klass)
        key=base kind SUBSEP klass
    }
    if(!(key in count))kind="no_matching_skip"
    print $1,$2,passing,passes,kind,count[key]+0,reason[key]
}
FNR>1 && $4>0 {emit("oracle","native",$4)}
FNR>1 && $5>0 {emit("native","oracle",$5)}
