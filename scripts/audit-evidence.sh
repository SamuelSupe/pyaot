#!/usr/bin/env bash
# Check the individual link inputs from an offline build against its frozen
# toolchain, runtime members and generated units. Preserve replayable samples.
set -euo pipefail
export LC_ALL=C
trial=$(realpath "${1:?clean build directory}")
out=${2:?fresh evidence directory}
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
cd "$trial/build"
sha256sum --quiet -c products.sha256
(cd ../../root && sha256sum --quiet -c ../toolchain.sha256)
compiler=$(awk '$2=="target/release/pyaot"{print $1}' products.sha256)
test "${#compiler}" -eq 64
printf 'combination\tapplication\tnative_objects\truntime_members\tsystem_inputs\n' >"$out/link-inputs.tsv"
for arch in aarch64 x86_64;do
    case "$arch" in
        aarch64) archive=target/release/libpyaot_runtime.a
            loader=/lib/ld-linux-aarch64.so.1;;
        x86_64) archive=target/x86_64-unknown-linux-gnu/release/libpyaot_runtime.a
            loader=/lib64/ld-linux-x86-64.so.2;;
    esac
    runtime=$(awk -v name="$archive" '$2==name{print $1}' products.sha256)
    test "${#runtime}" -eq 64
    ar t "$archive" >"$temp/$arch.members"
    for mode in generic optimized;do
        key=$arch-$mode
        echo "Verifying $key"
        for manifest in artifacts/"$key"/*.build.json;do
            app=${manifest%.build.json}
            dir=$app.evidence
            trap 'echo "Verification failed at $app line $LINENO" >&2' ERR
            elf=$(awk -v name="$app" '$2==name{print $1}' products.sha256)
            test "${#elf}" -eq 64
            cmp "$temp/$arch.members" "$dir/runtime-members.txt"
            jq -ce --arg name "${app##*/}" --arg app "$elf" --arg compiler "$compiler" \
                --arg runtime "$runtime" --arg arch "$arch" --arg mode "$mode" --arg loader "$loader" '
                . as $m | input as $inspect |
                if $inspect.build==$m and $inspect.elf==.artifact and
                    .status=="built" and .compiler_sha256==$compiler and .runtime_sha256==$runtime and
                    .target==($arch+"-unknown-linux-gnu") and .release==($mode=="optimized") and
                    .artifact.arch==$arch and .artifact.sha256==$app and
                    .artifact.metadata.abi==.abi and .artifact.metadata.functions==.native_functions and
                    .artifact.interpreter==$loader and .artifact.runtime_paths==[] and
                    .artifact.executable_stack==false and .artifact.python_link_detected==false and
                    .artifact.problems==[] and .artifact.python_symbols==[] and
                    (.artifact.executable_segments|length)>0 and
                    all(.artifact.executable_segments[]; .flags==5 and .file_bytes>0) and
                    (.artifact.needed|length)>0 and
                    (.artifact.needed-["libc.so.6","libgcc_s.so.1","libm.so.6",($loader|split("/")|last)])==[] and
                    .llvm_ir_sha256==.evidence["app.ll"] and .link_map_sha256==.evidence["link.map"] and
                    (.evidence|has("app.mir") and has("runtime-members.txt") and has("link.txt")) and
                    (.evidence|keys|map(select(endswith(".o")))|length)==.link_input_count and
                    all(.evidence|to_entries[]; (.key|test("^[a-zA-Z0-9._-]+$")) and
                        (.value|test("^[a-f0-9]{64}$")))
                then {name:$name,arch:$arch,mode:$mode,abi,compiler_sha256,runtime_sha256,
                    sha256:.artifact.sha256,bytes:.artifact.bytes,loader:.artifact.interpreter,
                    needed:.artifact.needed,executable_segments:.artifact.executable_segments,
                    native_functions,integer_guards,specialize,llvm_passes,link_input_count,
                    scalar_functions:([.optimizations[]|select(.scalar)]|length),
                    elided_copies:([.optimizations[].elided_copies]|add),
                    link_map_sha256,llvm_ir_sha256}
                else error("manifest or ELF mismatch for "+$arch+" "+$mode+" "+$name) end
            ' "$manifest" "$dir/inspection.json" >>"$out/artifacts.jsonl"
            jq -r '.evidence|to_entries[]|.value+"  "+.key' "$manifest" >"$temp/evidence"
            (cd "$dir"; sha256sum --quiet -c "$temp/evidence")
            # LLD prints paths as input:(section) or archive(member):(section).
            # The isolated roots do not contain spaces. Keep archive members
            # distinct from ordinary objects and synthetic linker sections.
            awk '$5~/:\(/ {sub(/:\(.*/,"",$5); seen[$5]=1}
                 END {for(k in seen)print k}' "$dir/link.map" |sort >"$temp/files"
            awk -v tools="$temp/tools" -v lib="/build/$archive" -v key="$key" -v app="${app##*/}" '
                FILENAME==ARGV[1]{members[$0]=1; next}
                FILENAME==ARGV[2]{units[$2]=1; next}
                $0=="<internal>" {next}
                index($0,lib "(")==1 {
                    name=substr($0,length(lib)+2,length($0)-length(lib)-2)
                    if(!(name in members)) exit 1
                    used++; next
                }
                index($0,"/build/artifacts/" key "/.pyaot-")==1 {
                    n=split($0,a,"/"); if(n!=6 || !units[a[n]] || a[n]!~/\.o$/) exit 1
                    compiled++; next
                }
                {sub(/\(.*/,""); if($0!~/^\/(usr\/)?lib\// && $0!~/^\/usr\/x86_64-linux-gnu\/lib\//) exit 1
                 tool[$0]=1}
                END {
                    if(!used || !compiled || !length(tool))exit 1
                    for(k in tool)print k >> tools
                    print key "\t" app "\t" compiled "\t" used "\t" length(tool)
                }
            ' "$temp/$arch.members" "$temp/evidence" "$temp/files" >>"$out/link-inputs.tsv"
        done
    done
done
trap - ERR
sort -u "$temp/tools" |while read -r path;do
    normal=$(realpath -ms -- "$path")
    normal=${normal/#\/lib\//\/usr\/lib\/}
    awk -v input=".$normal" '$2==input{print; found++}END{if(found!=1)exit 1}' ../../toolchain.sha256
done |sort -u >"$out/system.sha256"
jq -se '
    group_by(.arch,.mode) | if length==4 and
      all(.[]; (map(.name)|unique|length)==15 and length==15) and
      (map(map(.name)|sort)|unique|length)==1 and
      all(.[][]; if .mode=="optimized" then all(.specialize[];.) else .integer_guards==0 end)
    then map({arch:.[0].arch,mode:.[0].mode,applications:length,
              compiler_sha256:.[0].compiler_sha256,runtime_sha256:.[0].runtime_sha256,
              needed:(map(.needed[])|unique),loader:.[0].loader,
              bytes:(map(.bytes)|add),integer_guards:(map(.integer_guards)|add),
              scalar_functions:(map(.scalar_functions)|add),elided_copies:(map(.elided_copies)|add)})
    else error("unexpected clean build contents") end
' "$out/artifacts.jsonl" >"$out/summary.json"
# Retain the full compilation pipeline for three small examples and the
# inspection, link map, member list, symbols and entry disassembly for all.
tar -cf - artifacts/*/*.build.json artifacts/*/*.evidence/{*.txt,link.map,inspection.json} \
    artifacts/*/{integers,dispatch,s15}.evidence/{app.ll,app.mir,opt.bc,app.o} |
    xz -T2 -2 >"$out/links.tar.xz"
xz -T2 -3c build.strace >"$out/build.strace.xz"
xz -T2 -3c dependencies.json >"$out/dependencies.json.xz"
(cd "$out"; xz -t links.tar.xz build.strace.xz dependencies.json.xz)
echo 'Link inputs, evidence and ELF records passed'
