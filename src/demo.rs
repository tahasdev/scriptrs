//! Elle kurulmus IR demosu. On yuz karsilastirmasi ve `--ir-demo` icin tutulur.

use crate::ir::{BinOp, Expr, Func, Module, Param, Policy, Stmt, StructDef};
use crate::types::Ty;

pub fn demo_module() -> Module {
    // 1) u8 + u8: aralik 0..510, u8'e sigmaz -> `& 255` uretilir.
    let add_u8 = Func::new_export(
        "addU8",
        vec![
            Param::new("a", Ty::U8, Policy::Strict),
            Param::new("b", Ty::U8, Policy::Strict),
        ],
        Ty::U8,
        vec![Stmt::Return(Expr::bin(
            BinOp::Add,
            Expr::var("a"),
            Expr::var("b"),
        ))],
    );

    // 2) i32 in 0..=100: x + x kanitlanabilir sekilde tasmaz -> daraltma yok.
    let dbl = Func::new_export(
        "dbl",
        vec![Param::new("x", Ty::I32, Policy::Refine(0, 100))],
        Ty::I32,
        vec![
            Stmt::Let(
                "t".into(),
                Expr::bin(BinOp::Add, Expr::var("x"), Expr::var("x")),
            ),
            Stmt::Return(Expr::var("t")),
        ],
    );

    // 3) i32 wrap carpma: Math.imul.
    let mul = Func::new_export(
        "mulWrap",
        vec![
            Param::new("a", Ty::I32, Policy::Wrap),
            Param::new("b", Ty::I32, Policy::Wrap),
        ],
        Ty::I32,
        vec![Stmt::Return(Expr::bin(
            BinOp::Mul,
            Expr::var("a"),
            Expr::var("b"),
        ))],
    );

    // 4) Ic fonksiyon: guard yok. ((acc ^ i) + i) | 0
    let step = Func::new_internal(
        "step",
        vec![
            Param::new("acc", Ty::I32, Policy::Trusted),
            Param::new("i", Ty::I32, Policy::Trusted),
        ],
        Ty::I32,
        vec![Stmt::Return(Expr::bin(
            BinOp::Add,
            Expr::bin(BinOp::Xor, Expr::var("acc"), Expr::var("i")),
            Expr::var("i"),
        ))],
    );

    // 5) Sinirda bir kez Strict guard, iceride dongu + ic cagri.
    let loop_sum = Func::new_export(
        "loopSum",
        vec![Param::new("n", Ty::I32, Policy::Strict)],
        Ty::I32,
        vec![
            Stmt::Var("acc".into(), Expr::int(0, Ty::I32)),
            Stmt::For {
                var: "i".into(),
                start: Expr::int(0, Ty::I32),
                end: Expr::var("n"),
                body: vec![Stmt::Assign(
                    "acc".into(),
                    Expr::call("step", vec![Expr::var("acc"), Expr::var("i")]),
                )],
            },
            Stmt::Return(Expr::var("acc")),
        ],
    );

    // 6) u8 typed array toplami. Sinirda Strict guard, iceride indeks kanitli.
    let sum_u8 = Func::new_export(
        "sumU8",
        vec![Param::new("a", Ty::U8Arr, Policy::Strict)],
        Ty::I32,
        vec![
            Stmt::Var("s".into(), Expr::int(0, Ty::I32)),
            Stmt::For {
                var: "i".into(),
                start: Expr::int(0, Ty::U32),
                end: Expr::len(Expr::var("a")),
                body: vec![Stmt::Assign(
                    "s".into(),
                    Expr::bin(
                        BinOp::Add,
                        Expr::var("s"),
                        Expr::cast(Expr::index(Expr::var("a"), Expr::var("i")), Ty::I32),
                    ),
                )],
            },
            Stmt::Return(Expr::var("s")),
        ],
    );

    // 7) Struct dizisi toplami. Sinirda Trusted: eleman sekli dogrulanmiyor,
    //    alan erisimi tek hidden class varsayimina dayanir.
    let sum_points = Func::new_export(
        "sumPoints",
        vec![Param::new("a", Ty::StructArr(0), Policy::Trusted)],
        Ty::I32,
        vec![
            Stmt::Var("s".into(), Expr::int(0, Ty::I32)),
            Stmt::For {
                var: "i".into(),
                start: Expr::int(0, Ty::U32),
                end: Expr::len(Expr::var("a")),
                body: vec![
                    Stmt::Let("p".into(), Expr::index(Expr::var("a"), Expr::var("i"))),
                    Stmt::Assign(
                        "s".into(),
                        Expr::bin(
                            BinOp::Add,
                            Expr::bin(BinOp::Add, Expr::var("s"), Expr::field(Expr::var("p"), "x")),
                            Expr::field(Expr::var("p"), "y"),
                        ),
                    ),
                ],
            },
            Stmt::Return(Expr::var("s")),
        ],
    );

    // 8) Sabit duzenli struct olusturma: alan sirasi StructDef ile ayni.
    let make_point = Func::new_export(
        "makePoint",
        vec![
            Param::new("x", Ty::I32, Policy::Wrap),
            Param::new("y", Ty::I32, Policy::Wrap),
        ],
        Ty::Struct(0),
        vec![Stmt::Return(Expr::new_struct(
            0,
            vec![Expr::var("x"), Expr::var("y")],
        ))],
    );

    // 9) Guard tabanli indeks kaniti: i < a.len() && i >= 0.
    let read_u8 = Func::new_export(
        "readU8",
        vec![
            Param::new("a", Ty::U8Arr, Policy::Strict),
            Param::new("i", Ty::U32, Policy::Strict),
        ],
        Ty::U8,
        vec![
            Stmt::If {
                cond: Expr::bin(
                    BinOp::LogicalAnd,
                    Expr::bin(BinOp::Lt, Expr::var("i"), Expr::len(Expr::var("a"))),
                    Expr::bin(BinOp::Ge, Expr::var("i"), Expr::int(0, Ty::U32)),
                ),
                then: vec![Stmt::Return(Expr::index(Expr::var("a"), Expr::var("i")))],
                else_: vec![],
            },
            Stmt::Return(Expr::int(0, Ty::U8)),
        ],
    );

    // 10) while + break/continue.
    let skip_five = Func::new_export(
        "skipFive",
        vec![Param::new("n", Ty::U32, Policy::Strict)],
        Ty::U32,
        vec![
            Stmt::Var("i".into(), Expr::int(0, Ty::U32)),
            Stmt::Var("s".into(), Expr::int(0, Ty::U32)),
            Stmt::While {
                cond: Expr::bin(BinOp::Lt, Expr::var("i"), Expr::var("n")),
                body: vec![
                    Stmt::Assign(
                        "i".into(),
                        Expr::bin(BinOp::Add, Expr::var("i"), Expr::int(1, Ty::U32)),
                    ),
                    Stmt::If {
                        cond: Expr::bin(BinOp::Eq, Expr::var("i"), Expr::int(5, Ty::U32)),
                        then: vec![Stmt::Continue],
                        else_: vec![],
                    },
                    Stmt::If {
                        cond: Expr::bin(BinOp::Gt, Expr::var("i"), Expr::int(10, Ty::U32)),
                        then: vec![Stmt::Break],
                        else_: vec![],
                    },
                    Stmt::Assign(
                        "s".into(),
                        Expr::bin(BinOp::Add, Expr::var("s"), Expr::var("i")),
                    ),
                ],
            },
            Stmt::Return(Expr::var("s")),
        ],
    );

    // 11) Bolme/mod: sifir disi kanitlanamadigi icin helper'lar.
    let div_rem = Func::new_export(
        "divRem",
        vec![
            Param::new("a", Ty::I32, Policy::Strict),
            Param::new("b", Ty::I32, Policy::Strict),
        ],
        Ty::I32,
        vec![Stmt::Return(Expr::bin(
            BinOp::Add,
            Expr::bin(BinOp::Div, Expr::var("a"), Expr::var("b")),
            Expr::bin(BinOp::Rem, Expr::var("a"), Expr::var("b")),
        ))],
    );

    // 12) Mantiksal operatorler ve degil.
    let between = Func::new_export(
        "between",
        vec![
            Param::new("x", Ty::U32, Policy::Strict),
            Param::new("lo", Ty::U32, Policy::Strict),
            Param::new("hi", Ty::U32, Policy::Strict),
        ],
        Ty::Bool,
        vec![Stmt::Return(Expr::logical_not(Expr::bin(
            BinOp::LogicalOr,
            Expr::bin(BinOp::Lt, Expr::var("x"), Expr::var("lo")),
            Expr::bin(BinOp::Gt, Expr::var("x"), Expr::var("hi")),
        )))],
    );

    Module {
        funcs: vec![
            add_u8, dbl, mul, step, loop_sum, sum_u8, sum_points, make_point, read_u8, skip_five,
            div_rem, between,
        ],
        structs: vec![StructDef::new("Point", &[("x", Ty::I32), ("y", Ty::I32)])],
    }
}
