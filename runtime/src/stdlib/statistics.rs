//! Wichura's AS 241 inverse normal CDF. Coefficients and branch boundaries
//! ported from CPython 3.15.3 Modules/_statisticsmodule.c under PSF-2.0.
//! Use ordinary operations (not fused multiply-add) for matching rounding.
use super::*;

const A: [f64; 8] = [
    2509.0809287301227,
    33430.57558358813,
    67265.7709270087,
    45921.95393154987,
    13731.69376550946,
    1971.5909503065513,
    133.14166789178438,
    3.3871328727963665,
];
const B: [f64; 8] = [
    5226.495278852854,
    28729.085735721943,
    39307.89580009271,
    21213.794301586597,
    5394.196021424751,
    687.1870074920579,
    42.31333070160091,
    1.0,
];
const C: [f64; 8] = [
    0.0007745450142783414,
    0.022723844989269184,
    0.2417807251774506,
    1.2704582524523684,
    3.6478483247632045,
    5.769497221460691,
    4.630337846156546,
    1.4234371107496835,
];
const D: [f64; 8] = [
    1.0507500716444169e-9,
    0.0005475938084995345,
    0.015198666563616457,
    0.14810397642748008,
    0.6897673349851,
    1.6763848301838038,
    2.053191626637759,
    1.0,
];
const E: [f64; 8] = [
    2.0103343992922881e-7,
    0.000027115555687434876,
    0.0012426609473880784,
    0.026532189526576124,
    0.29656057182850487,
    1.7848265399172913,
    5.463784911164114,
    6.657904643501103,
];
const F: [f64; 8] = [
    2.0442631033899397e-15,
    1.421511758316446e-7,
    0.000018463183175100548,
    0.0007868691311456133,
    0.014875361290850615,
    0.1369298809227358,
    0.599832206555888,
    1.0,
];

fn polynomial(r: f64, coefficients: &[f64; 8]) -> f64 {
    coefficients[1..]
        .iter()
        .fold(coefficients[0], |v, &c| v * r + c)
}

pub fn inverse(vm: &mut Vm, args: &[V], kw: &Kw) -> Py {
    arity("_normal_dist_inv_cdf", args, 3, 3)?;
    no_kw("_normal_dist_inv_cdf", kw)?;
    let p = vm.real(&args[0])?;
    let mu = vm.real(&args[1])?;
    let sigma = vm.real(&args[2])?;
    if p <= 0.0 || p >= 1.0 {
        return Err(value_error("inv_cdf undefined for these parameters"));
    }
    let q = p - 0.5;
    let x = if q.abs() <= 0.425 {
        let r = 0.180625 - q * q;
        (polynomial(r, &A) * q) / polynomial(r, &B)
    } else {
        let tail = if q <= 0.0 { p } else { 1.0 - p };
        let root = (-tail.ln()).sqrt();
        let (r, num, den) = if root <= 5.0 {
            (root - 1.6, &C, &D)
        } else {
            (root - 5.0, &E, &F)
        };
        let result = polynomial(r, num) / polynomial(r, den);
        if q < 0.0 { -result } else { result }
    };
    Ok(V::float(mu + x * sigma))
}
