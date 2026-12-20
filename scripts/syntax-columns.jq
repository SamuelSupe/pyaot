# Read a check-syntax.sh rejections.json. Count only rejections with the
# expected line here. A wrong line or accepted input is a separate failure.
def different: .column != .original.column;
def family: .original.method | split(".")[1];
def counts:
    {cases:length, matching_column:(map(select(different|not))|length),
     different_columns:(map(select(different))|length)};
. as $report | .details |
if length==0 or length!=$report.cases or (map(.path)|unique|length)!=length or
   $report.missed!=[] or $report.rejected!=length or $report.matching_line!=length or
   any(.[]; .status!=1 or .rejected!=true or .path!=.original.path or
       .line!=.original.line or (.line|type)!="number" or
       (.column|type)!="number" or (.original.column|type)!="number") or
   (counts.matching_column)!=$report.matching_location
then error("incomplete syntax checks or inconsistent locations") else . end |
counts + {
    families:[group_by(family)[] | counts + {module:(.[0]|family)}],
    differences:[.[] | select(different) |
        {file:("tests/psf/syntax/"+.path), method:.original.method, line,
         cpython:{column:.original.column, message:.original.reason},
         pyaot:{column, code, message}}]
}
