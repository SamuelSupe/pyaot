//! Native operator functions deliberately do not bind an implicit instance
//! when stored as class attributes (e.g. glob._StringGlobber.concat_path).
use super::*;

pub fn init(ns: &V) {
    export(
        ns,
        "_operator",
        "_compare_digest abs add and_ call concat contains countOf delitem eq floordiv ge getitem gt iadd iand iconcat ifloordiv ilshift imatmul imod imul index indexOf inv ior ipow irshift is_ is_none is_not is_not_none isub itruediv ixor le lshift lt matmul mod mul ne neg not_ or_ pos pow rshift setitem sub truediv truth xor",
    );
    ns.put("invert", ns.attr("inv").unwrap());
}
impl Vm {
    pub(super) fn operator(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        if n == "call" {
            arity(n, args, 1, usize::MAX)?;
            return self.call(&args[0], &args[1..], kw);
        }
        no_kw(n, kw)?;
        let required = match n {
            "abs" | "index" | "inv" | "is_none" | "is_not_none" | "truth" | "not_" | "neg"
            | "pos" => 1,
            "setitem" => 3,
            _ => 2,
        };
        arity(n, args, required, required)?;
        let a = &args[0];
        let none = V::NONE;
        let b = args.get(1).unwrap_or(&none);
        match n {
            "abs" => self.builtin_call("abs", args, kw),
            "neg" => self.unary("-", a),
            "pos" => self.unary("+", a),
            "inv" => self.unary("~", a),
            "is_none" | "is_not_none" => Ok(V::bool(a.is_none() == (n == "is_none"))),
            "truth" | "not_" => Ok(V::bool(self.truth(a)? == (n == "truth"))),
            "is_" | "is_not" => Ok(V::bool(a.identical(b) == (n == "is_"))),
            "lt" => self.compare("<", a, b),
            "le" => self.compare("<=", a, b),
            "gt" => self.compare(">", a, b),
            "ge" => self.compare(">=", a, b),
            "eq" => self.compare("==", a, b),
            "ne" => self.compare("!=", a, b),
            "index" => self.index_integer(a).map(V::big),
            "getitem" => self.get_item(a, b),
            "delitem" => self.del_item(a, b),
            "setitem" => self.set_item(a, b, &args[2]),
            "contains" => self.compare("in", b, a),
            "countOf" | "indexOf" => {
                let it = self.iter(a)?;
                let mut number = 0;
                while let Some(x) = self.next(&it)? {
                    if self.same_or_equal(&x, b)? {
                        if n == "indexOf" {
                            return Ok(V::int(number));
                        }
                        number += 1;
                    } else if n == "indexOf" {
                        number += 1
                    }
                }
                if n == "indexOf" {
                    Err(value_error("sequence.index(x): x not in sequence"))
                } else {
                    Ok(V::int(number))
                }
            }
            _ => {
                let name = n.strip_prefix('i').unwrap_or(n);
                let op = match name {
                    "concat" => {
                        if !matches!(
                            a.storage().type_name().as_ref(),
                            "list"
                                | "str"
                                | "tuple"
                                | "bytes"
                                | "bytearray"
                                | "range"
                                | "memoryview"
                        ) && self.special(a, "__getitem__")?.is_none()
                        {
                            return Err(ty(format!(
                                "'{}' object can't be concatenated",
                                a.type_name()
                            )));
                        }
                        "+"
                    }
                    "add" => "+",
                    "sub" => "-",
                    "mul" => "*",
                    "matmul" => "@",
                    "floordiv" => "//",
                    "truediv" => "/",
                    "mod" => "%",
                    "pow" => "**",
                    "lshift" => "<<",
                    "rshift" => ">>",
                    "and" | "and_" => "&",
                    "or" | "or_" => "|",
                    "xor" => "^",
                    _ => return Err(unsupported(format!("_operator.{n}"))),
                };
                if n.starts_with('i') {
                    self.inplace(op, a, b)
                } else {
                    self.binary(op, a, b)
                }
            }
        }
    }
}
