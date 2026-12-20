//! CPython 3.15.3 Modules/cmathmodule.c Annex G constants (PSF License).
//! Rows/columns distinguish both zero signs. U is an unused finite entry.
use super::Pair;
use std::f64::consts::{FRAC_PI_2 as P12, FRAC_PI_4 as P14, PI as P};

const P34: f64 = P * 0.75;
const INF: f64 = f64::INFINITY;
const N: f64 = f64::NAN;
const U: f64 = N;

fn category(x: f64) -> usize {
    if x.is_nan() {
        6
    } else if x == f64::NEG_INFINITY {
        0
    } else if x == INF {
        5
    } else if x < 0.0 {
        1
    } else if x > 0.0 {
        4
    } else if x.is_sign_negative() {
        2
    } else {
        3
    }
}

pub(super) fn get(op: &str, x: f64, y: f64) -> Pair {
    let table = match op {
        "acos" => &ACOS,
        "acosh" => &ACOSH,
        "asinh" => &ASINH,
        "atanh" => &ATANH,
        "cosh" => &COSH,
        "exp" => &EXP,
        "log" => &LOG,
        "sinh" => &SINH,
        "sqrt" => &SQRT,
        "tanh" => &TANH,
        "rect" => &RECT,
        _ => unreachable!(),
    };
    table[category(x)][category(y)]
}

#[rustfmt::skip]
const ACOS:[[Pair;7];7]=[
    [(P34,INF)   , (P,INF)     , (P,INF)     , (P,-INF)    , (P,-INF)    , (P34,-INF)  , (N,INF)     ],
    [(P12,INF)   , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (P12,-INF)  , (N,N)       ],
    [(P12,INF)   , (U,U)       , (P12,0.)    , (P12,-0.)   , (U,U)       , (P12,-INF)  , (P12,N)     ],
    [(P12,INF)   , (U,U)       , (P12,0.)    , (P12,-0.)   , (U,U)       , (P12,-INF)  , (P12,N)     ],
    [(P12,INF)   , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (P12,-INF)  , (N,N)       ],
    [(P14,INF)   , (0.,INF)    , (0.,INF)    , (0.,-INF)   , (0.,-INF)   , (P14,-INF)  , (N,INF)     ],
    [(N,INF)     , (N,N)       , (N,N)       , (N,N)       , (N,N)       , (N,-INF)    , (N,N)       ],
];

#[rustfmt::skip]
const ACOSH:[[Pair;7];7]=[
    [(INF,-P34)  , (INF,-P)    , (INF,-P)    , (INF,P)     , (INF,P)     , (INF,P34)   , (INF,N)     ],
    [(INF,-P12)  , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (INF,P12)   , (N,N)       ],
    [(INF,-P12)  , (U,U)       , (0.,-P12)   , (0.,P12)    , (U,U)       , (INF,P12)   , (N,P12)     ],
    [(INF,-P12)  , (U,U)       , (0.,-P12)   , (0.,P12)    , (U,U)       , (INF,P12)   , (N,P12)     ],
    [(INF,-P12)  , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (INF,P12)   , (N,N)       ],
    [(INF,-P14)  , (INF,-0.)   , (INF,-0.)   , (INF,0.)    , (INF,0.)    , (INF,P14)   , (INF,N)     ],
    [(INF,N)     , (N,N)       , (N,N)       , (N,N)       , (N,N)       , (INF,N)     , (N,N)       ],
];

#[rustfmt::skip]
const ASINH:[[Pair;7];7]=[
    [(-INF,-P14) , (-INF,-0.)  , (-INF,-0.)  , (-INF,0.)   , (-INF,0.)   , (-INF,P14)  , (-INF,N)    ],
    [(-INF,-P12) , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (-INF,P12)  , (N,N)       ],
    [(-INF,-P12) , (U,U)       , (-0.,-0.)   , (-0.,0.)    , (U,U)       , (-INF,P12)  , (N,N)       ],
    [(INF,-P12)  , (U,U)       , (0.,-0.)    , (0.,0.)     , (U,U)       , (INF,P12)   , (N,N)       ],
    [(INF,-P12)  , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (INF,P12)   , (N,N)       ],
    [(INF,-P14)  , (INF,-0.)   , (INF,-0.)   , (INF,0.)    , (INF,0.)    , (INF,P14)   , (INF,N)     ],
    [(INF,N)     , (N,N)       , (N,-0.)     , (N,0.)      , (N,N)       , (INF,N)     , (N,N)       ],
];

#[rustfmt::skip]
const ATANH:[[Pair;7];7]=[
    [(-0.,-P12)  , (-0.,-P12)  , (-0.,-P12)  , (-0.,P12)   , (-0.,P12)   , (-0.,P12)   , (-0.,N)     ],
    [(-0.,-P12)  , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (-0.,P12)   , (N,N)       ],
    [(-0.,-P12)  , (U,U)       , (-0.,-0.)   , (-0.,0.)    , (U,U)       , (-0.,P12)   , (-0.,N)     ],
    [(0.,-P12)   , (U,U)       , (0.,-0.)    , (0.,0.)     , (U,U)       , (0.,P12)    , (0.,N)      ],
    [(0.,-P12)   , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (0.,P12)    , (N,N)       ],
    [(0.,-P12)   , (0.,-P12)   , (0.,-P12)   , (0.,P12)    , (0.,P12)    , (0.,P12)    , (0.,N)      ],
    [(0.,-P12)   , (N,N)       , (N,N)       , (N,N)       , (N,N)       , (0.,P12)    , (N,N)       ],
];

#[rustfmt::skip]
const COSH:[[Pair;7];7]=[
    [(INF,N)     , (U,U)       , (INF,0.)    , (INF,-0.)   , (U,U)       , (INF,N)     , (INF,N)     ],
    [(N,N)       , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (N,N)       , (N,N)       ],
    [(N,0.)      , (U,U)       , (1.,0.)     , (1.,-0.)    , (U,U)       , (N,0.)      , (N,0.)      ],
    [(N,0.)      , (U,U)       , (1.,-0.)    , (1.,0.)     , (U,U)       , (N,0.)      , (N,0.)      ],
    [(N,N)       , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (N,N)       , (N,N)       ],
    [(INF,N)     , (U,U)       , (INF,-0.)   , (INF,0.)    , (U,U)       , (INF,N)     , (INF,N)     ],
    [(N,N)       , (N,N)       , (N,0.)      , (N,0.)      , (N,N)       , (N,N)       , (N,N)       ],
];

#[rustfmt::skip]
const EXP:[[Pair;7];7]=[
    [(0.,0.)     , (U,U)       , (0.,-0.)    , (0.,0.)     , (U,U)       , (0.,0.)     , (0.,0.)     ],
    [(N,N)       , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (N,N)       , (N,N)       ],
    [(N,N)       , (U,U)       , (1.,-0.)    , (1.,0.)     , (U,U)       , (N,N)       , (N,N)       ],
    [(N,N)       , (U,U)       , (1.,-0.)    , (1.,0.)     , (U,U)       , (N,N)       , (N,N)       ],
    [(N,N)       , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (N,N)       , (N,N)       ],
    [(INF,N)     , (U,U)       , (INF,-0.)   , (INF,0.)    , (U,U)       , (INF,N)     , (INF,N)     ],
    [(N,N)       , (N,N)       , (N,-0.)     , (N,0.)      , (N,N)       , (N,N)       , (N,N)       ],
];

#[rustfmt::skip]
const LOG:[[Pair;7];7]=[
    [(INF,-P34)  , (INF,-P)    , (INF,-P)    , (INF,P)     , (INF,P)     , (INF,P34)   , (INF,N)     ],
    [(INF,-P12)  , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (INF,P12)   , (N,N)       ],
    [(INF,-P12)  , (U,U)       , (-INF,-P)   , (-INF,P)    , (U,U)       , (INF,P12)   , (N,N)       ],
    [(INF,-P12)  , (U,U)       , (-INF,-0.)  , (-INF,0.)   , (U,U)       , (INF,P12)   , (N,N)       ],
    [(INF,-P12)  , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (INF,P12)   , (N,N)       ],
    [(INF,-P14)  , (INF,-0.)   , (INF,-0.)   , (INF,0.)    , (INF,0.)    , (INF,P14)   , (INF,N)     ],
    [(INF,N)     , (N,N)       , (N,N)       , (N,N)       , (N,N)       , (INF,N)     , (N,N)       ],
];

#[rustfmt::skip]
const SINH:[[Pair;7];7]=[
    [(INF,N)     , (U,U)       , (-INF,-0.)  , (-INF,0.)   , (U,U)       , (INF,N)     , (INF,N)     ],
    [(N,N)       , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (N,N)       , (N,N)       ],
    [(0.,N)      , (U,U)       , (-0.,-0.)   , (-0.,0.)    , (U,U)       , (0.,N)      , (0.,N)      ],
    [(0.,N)      , (U,U)       , (0.,-0.)    , (0.,0.)     , (U,U)       , (0.,N)      , (0.,N)      ],
    [(N,N)       , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (N,N)       , (N,N)       ],
    [(INF,N)     , (U,U)       , (INF,-0.)   , (INF,0.)    , (U,U)       , (INF,N)     , (INF,N)     ],
    [(N,N)       , (N,N)       , (N,-0.)     , (N,0.)      , (N,N)       , (N,N)       , (N,N)       ],
];

#[rustfmt::skip]
const SQRT:[[Pair;7];7]=[
    [(INF,-INF)  , (0.,-INF)   , (0.,-INF)   , (0.,INF)    , (0.,INF)    , (INF,INF)   , (N,INF)     ],
    [(INF,-INF)  , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (INF,INF)   , (N,N)       ],
    [(INF,-INF)  , (U,U)       , (0.,-0.)    , (0.,0.)     , (U,U)       , (INF,INF)   , (N,N)       ],
    [(INF,-INF)  , (U,U)       , (0.,-0.)    , (0.,0.)     , (U,U)       , (INF,INF)   , (N,N)       ],
    [(INF,-INF)  , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (INF,INF)   , (N,N)       ],
    [(INF,-INF)  , (INF,-0.)   , (INF,-0.)   , (INF,0.)    , (INF,0.)    , (INF,INF)   , (INF,N)     ],
    [(INF,-INF)  , (N,N)       , (N,N)       , (N,N)       , (N,N)       , (INF,INF)   , (N,N)       ],
];

#[rustfmt::skip]
const TANH:[[Pair;7];7]=[
    [(-1.,0.)    , (U,U)       , (-1.,-0.)   , (-1.,0.)    , (U,U)       , (-1.,0.)    , (-1.,0.)    ],
    [(N,N)       , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (N,N)       , (N,N)       ],
    [(-0.0,N)    , (U,U)       , (-0.,-0.)   , (-0.,0.)    , (U,U)       , (-0.0,N)    , (-0.,N)     ],
    [(0.0,N)     , (U,U)       , (0.,-0.)    , (0.,0.)     , (U,U)       , (0.0,N)     , (0.,N)      ],
    [(N,N)       , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (N,N)       , (N,N)       ],
    [(1.,0.)     , (U,U)       , (1.,-0.)    , (1.,0.)     , (U,U)       , (1.,0.)     , (1.,0.)     ],
    [(N,N)       , (N,N)       , (N,-0.)     , (N,0.)      , (N,N)       , (N,N)       , (N,N)       ],
];

#[rustfmt::skip]
const RECT:[[Pair;7];7]=[
    [(INF,N)     , (U,U)       , (-INF,0.)   , (-INF,-0.)  , (U,U)       , (INF,N)     , (INF,N)     ],
    [(N,N)       , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (N,N)       , (N,N)       ],
    [(0.,0.)     , (U,U)       , (-0.,0.)    , (-0.,-0.)   , (U,U)       , (0.,0.)     , (0.,0.)     ],
    [(0.,0.)     , (U,U)       , (0.,-0.)    , (0.,0.)     , (U,U)       , (0.,0.)     , (0.,0.)     ],
    [(N,N)       , (U,U)       , (U,U)       , (U,U)       , (U,U)       , (N,N)       , (N,N)       ],
    [(INF,N)     , (U,U)       , (INF,-0.)   , (INF,0.)    , (U,U)       , (INF,N)     , (INF,N)     ],
    [(N,N)       , (N,N)       , (N,0.)      , (N,0.)      , (N,N)       , (N,N)       , (N,N)       ],
];
