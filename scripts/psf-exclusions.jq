# Read compare-psf.sh --export rows. A rule can match more than one test or
# overlap with another rule. Preserve all reasons but count each event once.
INDEX($selection[0].modules[]; .name) as $modules |
[inputs | split("\t") | select(.[2]=="EXCLUDED")
 | .[0] as $module | .[1] as $id | ($id | split(".")) as $parts
 | ["--exclude-id="+$id, "--exclude-class="+$parts[-2], "--exclude="+$parts[-1]] as $candidates
 | [$modules[$module].exclude[]
    | . as $rule | select($candidates | index($rule.selector))] as $rules
 | ($rules | map(.reason) | unique) as $reasons
 | {module:$module, id:$id, matches:$rules, group:
    (if ($reasons|length)==0 then "unresolved"
     elif ($reasons|length)==1 then $reasons[0]
     else "overlap" end)}
] as $rows |
{source:$selection[0].source, scope:"Excluded events observed by the reference run",
 selectors:([$selection[0].modules[].exclude[]]|length), excluded:($rows|length),
 counts:($rows|group_by(.group)|map({reason:.[0].group,count:length})|sort_by(-.count)),
 reasons:$selection[0].reasons, cases:$rows}
