#!/usr/bin/env bash
# Report version requirements from the ELF needs table, whose WEAK flags
# matter for deployment. This does not establish compatibility on older hosts.
set -euo pipefail
export LC_ALL=C
cd "${1:?clean build trial}/build"
while read -r digest file;do
    case "$file" in
        target/*/libpyaot_runtime.a) continue;;
        target/*/pyaot) role=compiler;;
        artifacts/*) role=program;;
        *) echo "Unknown product $file" >&2; exit 1;;
    esac
    printf '%s  %s\n' "$digest" "$file" | sha256sum --quiet -c -
    readelf -WV "$file" | awk -v path="$file" -v sha="$digest" -v role="$role" '
        $4=="File:" {library=$5; expected+=$7}
        $2=="Name:" {
            if (!library || ($5!="WEAK" && $5!="none")) exit 1
            print path,sha,role,library,$3,$5
            found++
        }
        END {if(!found || found!=expected)exit 1}'
done <products.sha256 | jq -Rse '
    def latest: sort_by(.name|split("_")[1]|split(".")|map(tonumber)) | last.name;
    split("\n") | map(select(length>0) | split(" ") |
        {path:.[0],sha256:.[1],role:.[2],library:.[3],name:.[4],weak:(.[5]=="WEAK")}) |
    [group_by(.path)[] |
        . as $all | (.[0]|{path,sha256,role}) + {
          glibc:(map(select((.weak|not) and (.name|startswith("GLIBC_"))))|latest),
          weak_glibc:(map(select(.weak and (.name|startswith("GLIBC_"))))|latest),
          needs:[$all[]|{library,name,weak}]}] |
    if length==0 or any(.[]; .glibc==null) then error("missing version requirements") else . end'
