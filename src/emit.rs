//! IR -> idiomatic JS. Tip kontrolü, aralık analizi ve guard üretimi burada.
//!
//! Kural: her ifade, kendi tipinin değerini üretir. Matematiksel sonuç aralığı
//! tipe sığıyorsa daraltma (|0, &255 ...) hiç yazılmaz.
//!
//! Sınır modeli: guard'lar yalnızca `exported` fonksiyonların girişinde çalışır.
//! İç fonksiyonlar guard taşımaz; çağıran taraf `Refine` aralıklarını derleme
//! zamanında kanıtlamak zorundadır.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::ir::{BinOp, Expr, Func, Module, Param, Policy, Stmt, StructDef};
use crate::range::Range;
use crate::types::Ty;

#[derive(Debug, Clone, PartialEq)]
pub enum CompileError {
    Unbound(String),
    Redeclared(String),
    NotMutable(String),
    Mismatch {
        left: Ty,
        right: Ty,
    },
    BadOperandType {
        op: BinOp,
        ty: Ty,
    },
    BadLoopType(Ty),
    LiteralOutOfRange {
        value: i128,
        ty: Ty,
    },
    BadLiteralType(Ty),
    InvalidRefinement {
        param: String,
    },
    ReturnMismatch {
        expected: Ty,
        found: Ty,
    },
    MissingReturn(String),
    CallToExported(String),
    ArityMismatch {
        func: String,
        expected: usize,
        found: usize,
    },
    RefinementNotProven {
        func: String,
        param_index: usize,
    },
    NotAnArray {
        ty: Ty,
    },
    BadIndexType(Ty),
    IndexNotProven {
        array: String,
        index: String,
    },
    NotAStruct(Ty),
    UnknownStruct(u32),
    UnknownField {
        struct_id: u32,
        field: String,
    },
    StructArity {
        struct_id: u32,
        expected: usize,
        found: usize,
    },
    UnsupportedArrayType(Ty),
    ArrayLengthNotProven,
    UnsupportedBoundaryPolicy {
        param: String,
        ty: Ty,
    },
    BadCast {
        from: Ty,
        to: Ty,
    },
    ConditionNotBool(Ty),
    BreakOutsideLoop,
    ContinueOutsideLoop,
    DivisionByZero,
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CompileError::Unbound(n) => write!(f, "tanimsiz isim: {n}"),
            CompileError::Redeclared(n) => write!(f, "isim zaten tanimli: {n}"),
            CompileError::NotMutable(n) => write!(f, "degisken degistirilemez (Var degil): {n}"),
            CompileError::Mismatch { left, right } => {
                write!(f, "tip uyusmazligi: {} ve {}", left.name(), right.name())
            }
            CompileError::BadOperandType { op, ty } => {
                write!(f, "{:?} islemi {} tipinde kullanilamaz", op, ty.name())
            }
            CompileError::BadLoopType(ty) => {
                write!(f, "dongu degiskeni tam sayi olmali, bulunan {}", ty.name())
            }
            CompileError::LiteralOutOfRange { value, ty } => {
                write!(f, "{} degeri {} tipine sigmiyor", value, ty.name())
            }
            CompileError::BadLiteralType(ty) => write!(f, "gecersiz literal tipi: {}", ty.name()),
            CompileError::InvalidRefinement { param } => {
                write!(f, "gecersiz aralik (refinement): {param}")
            }
            CompileError::ReturnMismatch { expected, found } => write!(
                f,
                "donus tipi uyusmuyor: beklenen {}, bulunan {}",
                expected.name(),
                found.name()
            ),
            CompileError::MissingReturn(n) => write!(f, "{n}: return yok"),
            CompileError::CallToExported(n) => {
                write!(f, "{n} disa aktarilmis, modul ici cagri icin ic fonksiyon olmali")
            }
            CompileError::ArityMismatch {
                func,
                expected,
                found,
            } => write!(
                f,
                "{func}: {expected} arguman bekleniyor, {found} verildi"
            ),
            CompileError::RefinementNotProven { func, param_index } => write!(
                f,
                "{func}: {}. argumanin araligi kanitlanamadi (Refine araligina sigdigi gosterilmeli)",
                param_index + 1
            ),
            CompileError::NotAnArray { ty } => {
                write!(f, "{} bir dizi tipi degil", ty.name())
            }
            CompileError::BadIndexType(ty) => {
                write!(f, "dizi indeksi tam sayi olmali, bulunan {}", ty.name())
            }
            CompileError::IndexNotProven { array, index } => write!(
                f,
                "{array}[{index}]: indeksin dizi siniri icinde oldugu kanitlanamadi \
                 (`for {index} in 0..{array}.len()` veya `if {index} < {array}.len()` guard'i gerekli)"
            ),
            CompileError::NotAStruct(ty) => {
                write!(f, "{} bir struct tipi degil", ty.name())
            }
            CompileError::UnknownStruct(id) => write!(f, "tanimsiz struct kimligi: {id}"),
            CompileError::UnknownField { struct_id, field } => {
                write!(f, "struct #{struct_id} icinde alan yok: {field}")
            }
            CompileError::StructArity {
                struct_id,
                expected,
                found,
            } => write!(
                f,
                "struct #{struct_id}: {expected} alan bekleniyor, {found} verildi"
            ),
            CompileError::UnsupportedArrayType(ty) => {
                write!(f, "desteklenmeyen dizi tipi: {}", ty.name())
            }
            CompileError::ArrayLengthNotProven => {
                write!(f, "dizi uzunlugu negatif olamaz; aralik kanitlanamadi")
            }
            CompileError::UnsupportedBoundaryPolicy { param, ty } => write!(
                f,
                "{param}: {} tipi icin sinirda yalnizca Trusted destekleniyor \
                 (eleman/alan dogrulamasi henuz yok)",
                ty.name()
            ),
            CompileError::BadCast { from, to } => write!(
                f,
                "{} -> {} donusumu desteklenmiyor (yalnizca aralik kanitli genisletme)",
                from.name(),
                to.name()
            ),
            CompileError::ConditionNotBool(ty) => {
                write!(f, "kosul bool olmali, bulunan {}", ty.name())
            }
            CompileError::BreakOutsideLoop => write!(f, "break yalnizca dongu icinde kullanilabilir"),
            CompileError::ContinueOutsideLoop => {
                write!(f, "continue yalnizca dongu icinde kullanilabilir")
            }
            CompileError::DivisionByZero => {
                write!(f, "bolen sifir; bolme/mod tanimsiz")
            }
        }
    }
}

impl std::error::Error for CompileError {}

struct Typed {
    code: String,
    ty: Ty,
    /// Tam sayı tiplerinde bilinen matematiksel aralık.
    range: Option<Range>,
}

#[derive(Clone)]
struct VarInfo {
    ty: Ty,
    range: Option<Range>,
    mutable: bool,
    /// `Some(a)` ise bu değişkenin `var < a.length` olduğu kanıtlanmıştır:
    /// döngü sınırı veya `if var < a.length` guard'ı. `var >= 0` ayrıca
    /// `range.lo` üzerinden kontrol edilir.
    bound_by: Option<String>,
}

type Env = HashMap<String, VarInfo>;

struct Sig {
    params: Vec<(Ty, Policy)>,
    ret: Ty,
    exported: bool,
}

type Sigs = HashMap<String, Sig>;

struct Ctx<'a> {
    sigs: &'a Sigs,
    structs: &'a [StructDef],
    ret: Ty,
    helpers: &'a Helpers,
}

#[derive(Default)]
struct Helpers {
    div: Cell<bool>,
    rem: Cell<bool>,
}

const DIV_HELPER: &str = "function $comet_div(a, b) {\n  if (b === 0) throw new RangeError(\"bolme sifir\");\n  return (a / b) | 0;\n}\n";
const REM_HELPER: &str = "function $comet_rem(a, b) {\n  if (b === 0) throw new RangeError(\"mod sifir\");\n  return (a % b) | 0;\n}\n";

fn describe(e: &Expr) -> String {
    match e {
        Expr::Var(n) => n.clone(),
        _ => "<ifade>".to_string(),
    }
}

/// `a[i]` erişiminde indeksin sınır içinde olduğu kanıtlanmış mı?
/// Kanıt yalnızca `for (let i = 0; i < a.length; i++)` kalıbından gelir.
fn index_is_proven(arr: &Expr, idx: &Expr, env: &Env) -> bool {
    match (arr, idx) {
        (Expr::Var(a), Expr::Var(i)) => {
            let Some(info) = env.get(i) else {
                return false;
            };
            let Some(bound) = info.bound_by.as_deref() else {
                return false;
            };
            bound == a.as_str()
                && info.range.map(|r| r.lo >= 0).unwrap_or(false)
                && env.get(a).map(|v| !v.mutable).unwrap_or(false)
        }
        _ => false,
    }
}

fn emit_expr(e: &Expr, env: &Env, ctx: &Ctx) -> Result<Typed, CompileError> {
    match e {
        Expr::Int(v, ty) => {
            let (lo, hi) = ty.int_bounds().ok_or(CompileError::BadLiteralType(*ty))?;
            if *v < lo || *v > hi {
                return Err(CompileError::LiteralOutOfRange { value: *v, ty: *ty });
            }
            let code = if *v < 0 {
                format!("({v})")
            } else {
                v.to_string()
            };
            Ok(Typed {
                code,
                ty: *ty,
                range: Some(Range::point(*v)),
            })
        }
        Expr::Float(v, ty) => {
            if !ty.is_float() {
                return Err(CompileError::BadLiteralType(*ty));
            }
            let raw = format!("{v:?}");
            let code = if *ty == Ty::F32 {
                format!("Math.fround({raw})")
            } else {
                raw
            };
            Ok(Typed {
                code,
                ty: *ty,
                range: None,
            })
        }
        Expr::Bool(v) => Ok(Typed {
            code: if *v { "true" } else { "false" }.to_string(),
            ty: Ty::Bool,
            range: None,
        }),
        Expr::Var(name) => {
            let info = env
                .get(name)
                .ok_or_else(|| CompileError::Unbound(name.clone()))?;
            Ok(Typed {
                code: name.clone(),
                ty: info.ty,
                range: info.range,
            })
        }
        Expr::Bin(op, a, b) => {
            let l = emit_expr(a, env, ctx)?;
            let r = emit_expr(b, env, ctx)?;
            if l.ty != r.ty {
                return Err(CompileError::Mismatch {
                    left: l.ty,
                    right: r.ty,
                });
            }
            emit_bin(*op, l, r, ctx.helpers)
        }
        Expr::Not(inner) => {
            let t = emit_expr(inner, env, ctx)?;
            if t.ty != Ty::Bool {
                return Err(CompileError::ConditionNotBool(t.ty));
            }
            Ok(Typed {
                code: format!("(!{})", t.code),
                ty: Ty::Bool,
                range: None,
            })
        }
        Expr::Call(name, args) => {
            let sig = ctx
                .sigs
                .get(name)
                .ok_or_else(|| CompileError::Unbound(name.clone()))?;
            if sig.exported {
                return Err(CompileError::CallToExported(name.clone()));
            }
            if sig.params.len() != args.len() {
                return Err(CompileError::ArityMismatch {
                    func: name.clone(),
                    expected: sig.params.len(),
                    found: args.len(),
                });
            }
            let mut codes = Vec::with_capacity(args.len());
            for (i, (arg, (pty, pol))) in args.iter().zip(sig.params.iter()).enumerate() {
                let t = emit_expr(arg, env, ctx)?;
                if t.ty != *pty {
                    return Err(CompileError::Mismatch {
                        left: *pty,
                        right: t.ty,
                    });
                }
                if let Policy::Refine(lo, hi) = pol {
                    let wanted = Range { lo: *lo, hi: *hi };
                    let proven = t.range.map(|r| r.within(wanted)).unwrap_or(false);
                    if !proven {
                        return Err(CompileError::RefinementNotProven {
                            func: name.clone(),
                            param_index: i,
                        });
                    }
                }
                codes.push(t.code);
            }
            Ok(Typed {
                code: format!("{}({})", name, codes.join(", ")),
                ty: sig.ret,
                range: Range::of_ty(sig.ret),
            })
        }
        Expr::NewArr(ty, len) => {
            if *ty != Ty::U8Arr {
                return Err(CompileError::UnsupportedArrayType(*ty));
            }
            let l = emit_expr(len, env, ctx)?;
            if !l.ty.is_int() {
                return Err(CompileError::BadIndexType(l.ty));
            }
            if !l.range.map(|r| r.lo >= 0).unwrap_or(false) {
                return Err(CompileError::ArrayLengthNotProven);
            }
            Ok(Typed {
                code: format!("new Uint8Array({})", l.code),
                ty: Ty::U8Arr,
                range: None,
            })
        }
        Expr::Len(inner) => {
            let a = emit_expr(inner, env, ctx)?;
            if !a.ty.is_array() {
                return Err(CompileError::NotAnArray { ty: a.ty });
            }
            Ok(Typed {
                code: format!("{}.length", a.code),
                ty: Ty::U32,
                range: Some(Range {
                    lo: 0,
                    hi: u32::MAX as i128,
                }),
            })
        }
        Expr::Index(arr, idx) => {
            let a = emit_expr(arr, env, ctx)?;
            let i = emit_expr(idx, env, ctx)?;
            if !i.ty.is_int() {
                return Err(CompileError::BadIndexType(i.ty));
            }
            if !index_is_proven(arr, idx, env) {
                return Err(CompileError::IndexNotProven {
                    array: describe(arr),
                    index: describe(idx),
                });
            }
            match a.ty {
                Ty::U8Arr => Ok(Typed {
                    code: format!("{}[{}]", a.code, i.code),
                    ty: Ty::U8,
                    range: Some(Range { lo: 0, hi: 255 }),
                }),
                Ty::StructArr(id) => {
                    if id as usize >= ctx.structs.len() {
                        return Err(CompileError::UnknownStruct(id));
                    }
                    Ok(Typed {
                        code: format!("{}[{}]", a.code, i.code),
                        ty: Ty::Struct(id),
                        range: None,
                    })
                }
                _ => Err(CompileError::NotAnArray { ty: a.ty }),
            }
        }
        Expr::NewStruct(id, vals) => {
            let def = ctx
                .structs
                .get(*id as usize)
                .ok_or(CompileError::UnknownStruct(*id))?;
            if def.fields.len() != vals.len() {
                return Err(CompileError::StructArity {
                    struct_id: *id,
                    expected: def.fields.len(),
                    found: vals.len(),
                });
            }
            let mut parts = Vec::with_capacity(vals.len());
            for ((fname, fty), v) in def.fields.iter().zip(vals.iter()) {
                let t = emit_expr(v, env, ctx)?;
                if t.ty != *fty {
                    return Err(CompileError::Mismatch {
                        left: *fty,
                        right: t.ty,
                    });
                }
                parts.push(format!("{fname}: {}", t.code));
            }
            Ok(Typed {
                code: format!("{{ {} }}", parts.join(", ")),
                ty: Ty::Struct(*id),
                range: None,
            })
        }
        Expr::Field(obj, name) => {
            let o = emit_expr(obj, env, ctx)?;
            let id = o.ty.struct_id().ok_or(CompileError::NotAStruct(o.ty))?;
            let def = ctx
                .structs
                .get(id as usize)
                .ok_or(CompileError::UnknownStruct(id))?;
            let (_, fty) = def.field(name).ok_or_else(|| CompileError::UnknownField {
                struct_id: id,
                field: name.clone(),
            })?;
            Ok(Typed {
                code: format!("{}.{}", o.code, name),
                ty: fty,
                range: Range::of_ty(fty),
            })
        }
        Expr::Cast(inner, to) => {
            let t = emit_expr(inner, env, ctx)?;
            if t.ty == *to {
                return Ok(t);
            }
            match (t.ty, *to) {
                (from, target) if from.is_int() && target.is_int() => {
                    let bounds = Range::of_ty(target).unwrap();
                    let fits = t.range.map(|r| r.within(bounds)).unwrap_or(false);
                    if !fits {
                        return Err(CompileError::BadCast { from, to: target });
                    }
                    Ok(Typed {
                        code: t.code,
                        ty: target,
                        range: t.range,
                    })
                }
                (Ty::F32, Ty::F64) => Ok(Typed {
                    code: t.code,
                    ty: Ty::F64,
                    range: None,
                }),
                (Ty::F64, Ty::F32) => Ok(Typed {
                    code: format!("Math.fround({})", t.code),
                    ty: Ty::F32,
                    range: None,
                }),
                _ => Err(CompileError::BadCast {
                    from: t.ty,
                    to: *to,
                }),
            }
        }
    }
}

fn emit_bin(op: BinOp, l: Typed, r: Typed, helpers: &Helpers) -> Result<Typed, CompileError> {
    let ty = l.ty;
    match op {
        BinOp::Add | BinOp::Sub | BinOp::Mul => {
            if !(ty.is_int() || ty.is_float()) {
                return Err(CompileError::BadOperandType { op, ty });
            }
            let sym = match op {
                BinOp::Add => "+",
                BinOp::Sub => "-",
                _ => "*",
            };
            let plain = format!("({} {} {})", l.code, sym, r.code);

            if ty.is_float() {
                let code = if ty == Ty::F32 {
                    format!("Math.fround{plain}")
                } else {
                    plain
                };
                return Ok(Typed {
                    code,
                    ty,
                    range: None,
                });
            }

            let (lr, rr) = (l.range.unwrap(), r.range.unwrap());
            let true_range = match op {
                BinOp::Add => lr.plus(rr),
                BinOp::Sub => lr.minus(rr),
                _ => lr.times(rr),
            };
            let ty_range = Range::of_ty(ty).unwrap();

            // Kanıtlanmış: daraltma yok.
            if true_range.within(ty_range) {
                return Ok(Typed {
                    code: plain,
                    ty,
                    range: Some(true_range),
                });
            }

            // Kanıtlanamadı: wrapping semantiği.
            let code = match (op, ty) {
                (BinOp::Mul, Ty::I32) => format!("Math.imul({}, {})", l.code, r.code),
                (BinOp::Mul, Ty::U32) => {
                    format!("(Math.imul({}, {}) >>> 0)", l.code, r.code)
                }
                _ => ty.narrow(&plain),
            };
            Ok(Typed {
                code,
                ty,
                range: Some(ty_range),
            })
        }
        BinOp::Div | BinOp::Rem => {
            let sym = if op == BinOp::Div { "/" } else { "%" };
            if ty.is_float() {
                let plain = format!("({} {} {})", l.code, sym, r.code);
                let code = if ty == Ty::F32 {
                    format!("Math.fround{plain}")
                } else {
                    plain
                };
                return Ok(Typed {
                    code,
                    ty,
                    range: None,
                });
            }
            if !ty.is_int() {
                return Err(CompileError::BadOperandType { op, ty });
            }

            let (lr, rr) = (l.range.unwrap(), r.range.unwrap());
            if rr == Range::point(0) {
                return Err(CompileError::DivisionByZero);
            }
            let ty_range = Range::of_ty(ty).unwrap();
            let nonzero = rr.lo > 0 || rr.hi < 0;

            if nonzero {
                let raw_range = if op == BinOp::Div {
                    divide_range(lr, rr)
                } else {
                    remainder_range(lr, rr)
                };
                let range = raw_range.filter(|r| r.within(ty_range)).unwrap_or(ty_range);
                let plain = format!("({} {} {})", l.code, sym, r.code);
                return Ok(Typed {
                    code: ty.narrow(&plain),
                    ty,
                    range: Some(range),
                });
            }

            let (flag, helper) = match op {
                BinOp::Div => (&helpers.div, "$comet_div"),
                _ => (&helpers.rem, "$comet_rem"),
            };
            flag.set(true);
            Ok(Typed {
                code: ty.narrow(&format!("{}({}, {})", helper, l.code, r.code)),
                ty,
                range: Some(ty_range),
            })
        }
        BinOp::And | BinOp::Or | BinOp::Xor | BinOp::Shl | BinOp::Shr => {
            if !ty.is_int() {
                return Err(CompileError::BadOperandType { op, ty });
            }
            // Kaydırma sayısı JS'te mod 32 alınır (Rust'tan farklı, belgelendi).
            let sym = match op {
                BinOp::And => "&",
                BinOp::Or => "|",
                BinOp::Xor => "^",
                BinOp::Shl => "<<",
                _ => {
                    if ty == Ty::U32 {
                        ">>>"
                    } else {
                        ">>"
                    }
                }
            };
            let plain = format!("({} {} {})", l.code, sym, r.code);
            let needs_narrow = match op {
                BinOp::Shl => ty != Ty::I32,
                BinOp::And | BinOp::Or | BinOp::Xor => ty == Ty::U32,
                _ => false,
            };
            let code = if needs_narrow {
                ty.narrow(&plain)
            } else {
                plain
            };
            Ok(Typed {
                code,
                ty,
                range: Range::of_ty(ty),
            })
        }
        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
            if !(ty.is_int() || ty.is_float()) {
                return Err(CompileError::BadOperandType { op, ty });
            }
            let sym = match op {
                BinOp::Lt => "<",
                BinOp::Le => "<=",
                BinOp::Gt => ">",
                _ => ">=",
            };
            Ok(Typed {
                code: format!("({} {} {})", l.code, sym, r.code),
                ty: Ty::Bool,
                range: None,
            })
        }
        BinOp::Eq | BinOp::Ne => {
            if !(ty.is_int() || ty.is_float() || ty == Ty::Bool) {
                return Err(CompileError::BadOperandType { op, ty });
            }
            let sym = if op == BinOp::Eq { "===" } else { "!==" };
            Ok(Typed {
                code: format!("({} {} {})", l.code, sym, r.code),
                ty: Ty::Bool,
                range: None,
            })
        }
        BinOp::LogicalAnd | BinOp::LogicalOr => {
            if ty != Ty::Bool {
                return Err(CompileError::BadOperandType { op, ty });
            }
            let sym = if op == BinOp::LogicalAnd { "&&" } else { "||" };
            Ok(Typed {
                code: format!("({} {} {})", l.code, sym, r.code),
                ty: Ty::Bool,
                range: None,
            })
        }
    }
}

/// Sıfırı dışlayan bir bölen aralığı için kesirli bölmenin tam sayı sonucu.
/// `None`: aralık güvenilir biçimde daraltılamadı.
fn divide_range(a: Range, b: Range) -> Option<Range> {
    if b.lo <= 0 && b.hi >= 0 {
        return None;
    }
    let q = [a.lo / b.lo, a.lo / b.hi, a.hi / b.lo, a.hi / b.hi];
    Some(Range {
        lo: *q.iter().min().unwrap(),
        hi: *q.iter().max().unwrap(),
    })
}

/// Sıfırı dışlayan bir bölen aralığı için kalanın muhafazakâr aralığı.
fn remainder_range(a: Range, b: Range) -> Option<Range> {
    if b.lo <= 0 && b.hi >= 0 {
        return None;
    }
    let max_abs_b = b.lo.abs().max(b.hi.abs());
    let max_abs_a = a.lo.abs().max(a.hi.abs());
    let bound = (max_abs_b - 1).min(max_abs_a);
    let (lo, hi) = if a.lo >= 0 {
        (0, bound)
    } else if a.hi <= 0 {
        (-bound, 0)
    } else {
        (-bound, bound)
    };
    Some(Range { lo, hi })
}

fn validated_refine(p: &Param, lo: i128, hi: i128) -> Result<Range, CompileError> {
    let bounds = Range::of_ty(p.ty).ok_or_else(|| CompileError::InvalidRefinement {
        param: p.name.clone(),
    })?;
    let r = Range { lo, hi };
    if lo > hi || !r.within(bounds) {
        return Err(CompileError::InvalidRefinement {
            param: p.name.clone(),
        });
    }
    Ok(r)
}

/// İç fonksiyon parametresi: guard yok, aralık Refine'dan ya da tipten gelir.
fn internal_param_range(p: &Param) -> Result<Option<Range>, CompileError> {
    if matches!(p.policy, Policy::Refine(..)) && !p.ty.is_int() {
        return Err(CompileError::InvalidRefinement {
            param: p.name.clone(),
        });
    }
    match p.policy {
        Policy::Refine(lo, hi) => Ok(Some(validated_refine(p, lo, hi)?)),
        _ => Ok(Range::of_ty(p.ty)),
    }
}

/// Dışa aktarılan fonksiyonun parametresi için guard satırları ve içeride geçerli aralık.
fn param_prelude(p: &Param) -> Result<(Vec<String>, Option<Range>), CompileError> {
    let n = &p.name;
    let tn = p.ty.name();
    let ty_range = Range::of_ty(p.ty);

    if matches!(p.policy, Policy::Refine(..)) && !p.ty.is_int() {
        return Err(CompileError::InvalidRefinement {
            param: p.name.clone(),
        });
    }

    match p.ty {
        Ty::U8Arr => {
            if p.policy == Policy::Trusted {
                return Ok((vec![], None));
            }
            return Ok((
                vec![format!(
                    "  if (!({n} instanceof Uint8Array)) throw new TypeError(\"{n}: Uint8Array bekleniyor\");"
                )],
                None,
            ));
        }
        Ty::Struct(_) | Ty::StructArr(_) => {
            if p.policy != Policy::Trusted {
                return Err(CompileError::UnsupportedBoundaryPolicy {
                    param: n.clone(),
                    ty: p.ty,
                });
            }
            return Ok((vec![], None));
        }
        _ => {}
    }

    let type_check = |n: &str| -> String {
        if p.ty.is_int() {
            // Tipe sığmıyorsa (veya number değilse) narrow(x) !== x olur.
            format!("{} !== {}", p.ty.narrow(n), n)
        } else if p.ty == Ty::F32 {
            format!("typeof {n} !== \"number\" || ({n} === {n} && Math.fround({n}) !== {n})")
        } else if p.ty == Ty::F64 {
            format!("typeof {n} !== \"number\"")
        } else {
            format!("typeof {n} !== \"boolean\"")
        }
    };

    match p.policy {
        Policy::Trusted => Ok((vec![], ty_range)),
        Policy::Wrap => {
            if p.ty == Ty::Bool || p.ty == Ty::F64 {
                return Ok((vec![], ty_range));
            }
            Ok((vec![format!("  {n} = {};", p.ty.narrow(n))], ty_range))
        }
        Policy::Strict => Ok((
            vec![format!(
                "  if ({}) throw new TypeError(\"{n}: {tn} bekleniyor\");",
                type_check(n)
            )],
            ty_range,
        )),
        Policy::Refine(lo, hi) => {
            let r = validated_refine(p, lo, hi)?;
            Ok((
                vec![format!(
                    "  if ({} || {n} < {lo} || {n} > {hi}) throw new RangeError(\"{n}: {tn} [{lo}, {hi}] bekleniyor\");",
                    type_check(n)
                )],
                Some(r),
            ))
        }
    }
}

/// Bir bloğun kontrol akışı sonucu.
#[derive(Clone, Copy)]
struct Flow {
    /// Blok sonundan sonraki statement'a düşülebilir mi?
    falls_through: bool,
    /// Blok kesin olarak fonksiyondan `return` ile mi ayrılıyor?
    returns: bool,
}

impl Flow {
    const NORMAL: Flow = Flow {
        falls_through: true,
        returns: false,
    };
    const RETURN: Flow = Flow {
        falls_through: false,
        returns: true,
    };
    const BREAK: Flow = Flow {
        falls_through: false,
        returns: false,
    };
    const CONTINUE: Flow = Flow {
        falls_through: false,
        returns: false,
    };
}

fn tighten_lo(info: &mut VarInfo, lo: i128) {
    if let Some(range) = info.range {
        if lo <= range.hi {
            info.range = Some(Range {
                lo: range.lo.max(lo),
                hi: range.hi,
            });
        }
    }
}

fn tighten_hi(info: &mut VarInfo, hi: i128) {
    if let Some(range) = info.range {
        if hi >= range.lo {
            info.range = Some(Range {
                lo: range.lo,
                hi: range.hi.min(hi),
            });
        }
    }
}

fn intersect_range(info: &mut VarInfo, other: Range) {
    if let Some(range) = info.range {
        let lo = range.lo.max(other.lo);
        let hi = range.hi.min(other.hi);
        if lo <= hi {
            info.range = Some(Range { lo, hi });
        }
    }
}

fn set_point(info: &mut VarInfo, value: i128) {
    if let Some(range) = info.range {
        if range.lo <= value && value <= range.hi {
            info.range = Some(Range::point(value));
        }
    }
}

/// Tek aralikla temsil edilebiliyorsa sifiri araliktan cikar.
/// Iki tarafa da yayilan aralikta (orn. tam i32) temsil edilemez; dokunulmaz.
fn exclude_zero(info: &mut VarInfo) {
    if let Some(range) = info.range {
        if range.lo >= 0 && range.hi > 0 {
            info.range = Some(Range {
                lo: range.lo.max(1),
                hi: range.hi,
            });
        } else if range.hi <= 0 && range.lo < 0 {
            info.range = Some(Range {
                lo: range.lo,
                hi: range.hi.min(-1),
            });
        }
    }
}

fn known_range(e: &Expr, env: &Env) -> Option<Range> {
    match e {
        Expr::Int(v, _) => Some(Range::point(*v)),
        Expr::Var(name) => env.get(name).and_then(|v| v.range),
        Expr::Len(_) => Some(Range {
            lo: 0,
            hi: u32::MAX as i128,
        }),
        Expr::Cast(inner, _) => known_range(inner, env),
        _ => None,
    }
}

fn len_array(e: &Expr) -> Option<&str> {
    match e {
        Expr::Len(inner) => match &**inner {
            Expr::Var(name) => Some(name.as_str()),
            _ => None,
        },
        _ => None,
    }
}

fn flip_comparison(op: BinOp) -> BinOp {
    match op {
        BinOp::Lt => BinOp::Gt,
        BinOp::Le => BinOp::Ge,
        BinOp::Gt => BinOp::Lt,
        BinOp::Ge => BinOp::Le,
        other => other,
    }
}

fn apply_comparison(op: BinOp, lhs: &Expr, rhs: &Expr, truth: bool, env: &mut Env) {
    let (name, other, op) = match (lhs, rhs) {
        (Expr::Var(name), other) => (name.as_str(), other, op),
        (other, Expr::Var(name)) => (name.as_str(), other, flip_comparison(op)),
        _ => return,
    };
    let Some(other_range) = known_range(other, env) else {
        return;
    };
    let len_bound = len_array(other).map(str::to_string);
    let len_bound_allowed = len_bound
        .as_deref()
        .map(|arr| env.get(arr).map(|v| !v.mutable).unwrap_or(false))
        .unwrap_or(false);
    let Some(info) = env.get_mut(name) else {
        return;
    };
    if !info.ty.is_int() {
        return;
    }

    match op {
        BinOp::Lt => {
            if truth {
                tighten_hi(info, other_range.hi - 1);
                if len_bound_allowed {
                    info.bound_by = len_bound.clone();
                }
            } else {
                tighten_lo(info, other_range.lo);
                if len_bound.is_some() {
                    info.bound_by = None;
                }
            }
        }
        BinOp::Le => {
            if truth {
                tighten_hi(info, other_range.hi);
            } else {
                tighten_lo(info, other_range.lo + 1);
                if len_bound.is_some() {
                    info.bound_by = None;
                }
            }
        }
        BinOp::Gt => {
            if truth {
                tighten_lo(info, other_range.lo + 1);
                if len_bound.is_some() {
                    info.bound_by = None;
                }
            } else {
                tighten_hi(info, other_range.hi);
            }
        }
        BinOp::Ge => {
            if truth {
                tighten_lo(info, other_range.lo);
                if len_bound.is_some() {
                    info.bound_by = None;
                }
            } else {
                tighten_hi(info, other_range.hi - 1);
                if len_bound_allowed {
                    info.bound_by = len_bound.clone();
                }
            }
        }
        BinOp::Eq => {
            if truth {
                intersect_range(info, other_range);
                if len_bound.is_some() {
                    info.bound_by = None;
                }
            } else if other_range == Range::point(0) {
                exclude_zero(info);
            }
        }
        BinOp::Ne if truth && other_range == Range::point(0) => {
            exclude_zero(info);
        }
        BinOp::Ne if !truth && other_range.lo == other_range.hi => {
            set_point(info, other_range.lo);
            if len_bound.is_some() {
                info.bound_by = None;
            }
        }
        _ => {}
    }
}

fn apply_condition(cond: &Expr, truth: bool, env: &mut Env) {
    match cond {
        Expr::Not(inner) => apply_condition(inner, !truth, env),
        Expr::Bin(op, a, b) => match op {
            BinOp::LogicalAnd => {
                if truth {
                    apply_condition(a, true, env);
                    apply_condition(b, true, env);
                }
            }
            BinOp::LogicalOr => {
                if !truth {
                    apply_condition(a, false, env);
                    apply_condition(b, false, env);
                }
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne => {
                apply_comparison(*op, a, b, truth, env);
            }
            _ => {}
        },
        _ => {}
    }
}

/// Koşulun doğru/yanlış olduğu dal için ortam kopyası.
fn refine_cond(cond: &Expr, truth: bool, env: &Env) -> Env {
    let mut refined = env.clone();
    apply_condition(cond, truth, &mut refined);
    refined
}

fn join_var(a: &VarInfo, b: &VarInfo) -> VarInfo {
    let range = if a.ty.is_int() {
        match (a.range, b.range) {
            (Some(x), Some(y)) => Some(Range {
                lo: x.lo.min(y.lo),
                hi: x.hi.max(y.hi),
            }),
            _ => Range::of_ty(a.ty),
        }
    } else {
        a.range.or(b.range)
    };
    VarInfo {
        ty: a.ty,
        range,
        mutable: a.mutable,
        bound_by: if a.bound_by == b.bound_by {
            a.bound_by.clone()
        } else {
            None
        },
    }
}

fn merge_env(pre: &Env, then_env: &Env, else_env: &Env, then_flow: Flow, else_flow: Flow) -> Env {
    if !then_flow.falls_through && !else_flow.falls_through {
        return pre.clone();
    }
    if !then_flow.falls_through {
        return else_env.clone();
    }
    if !else_flow.falls_through {
        return then_env.clone();
    }

    let mut merged = pre.clone();
    for (name, pre_info) in pre {
        let then_info = then_env.get(name).unwrap_or(pre_info);
        let else_info = else_env.get(name).unwrap_or(pre_info);
        merged.insert(name.clone(), join_var(then_info, else_info));
    }
    merged
}

/// Döngü gövdesi bir veya daha fazla kez çalışmış olabilir; dış ortamı
/// gövde sonrası durumla birleştir. Değişmeyen değişkenlerde kanıt korunur.
fn join_loop_env(pre: &Env, after: &Env) -> Env {
    let mut merged = pre.clone();
    for (name, pre_info) in pre {
        if let Some(after_info) = after.get(name) {
            merged.insert(name.clone(), join_var(pre_info, after_info));
        }
    }
    merged
}

fn finish_block(flow: Flow, env: &mut Env, before: &HashSet<String>) -> Flow {
    env.retain(|k, _| before.contains(k));
    flow
}

fn emit_block(
    stmts: &[Stmt],
    env: &mut Env,
    ctx: &Ctx,
    indent: usize,
    out: &mut String,
    loop_depth: usize,
) -> Result<Flow, CompileError> {
    let pad = "  ".repeat(indent);
    let before: HashSet<String> = env.keys().cloned().collect();

    for s in stmts {
        match s {
            Stmt::Let(name, e) | Stmt::Var(name, e) => {
                if env.contains_key(name) {
                    return Err(CompileError::Redeclared(name.clone()));
                }
                let t = emit_expr(e, env, ctx)?;
                let mutable = matches!(s, Stmt::Var(..));
                out.push_str(&format!("{pad}let {name} = {};\n", t.code));
                let range = if mutable {
                    // Muhafazakâr: atamalar akıştan bağımsız tipin tüm aralığını üretebilir.
                    Range::of_ty(t.ty)
                } else {
                    t.range
                };
                env.insert(
                    name.clone(),
                    VarInfo {
                        ty: t.ty,
                        range,
                        mutable,
                        bound_by: None,
                    },
                );
            }
            Stmt::Assign(name, e) => {
                let info = env
                    .get(name)
                    .cloned()
                    .ok_or_else(|| CompileError::Unbound(name.clone()))?;
                if !info.mutable {
                    return Err(CompileError::NotMutable(name.clone()));
                }
                let t = emit_expr(e, env, ctx)?;
                if t.ty != info.ty {
                    return Err(CompileError::Mismatch {
                        left: info.ty,
                        right: t.ty,
                    });
                }
                out.push_str(&format!("{pad}{name} = {};\n", t.code));
                env.insert(
                    name.clone(),
                    VarInfo {
                        ty: info.ty,
                        range: Range::of_ty(info.ty),
                        mutable: true,
                        bound_by: None,
                    },
                );
                // Bu değişkene bağlı indeks kanıtları artık geçersiz.
                for v in env.values_mut() {
                    if v.bound_by.as_deref() == Some(name.as_str()) {
                        v.bound_by = None;
                    }
                }
            }
            Stmt::IndexSet(arr, idx, val) => {
                let a = emit_expr(arr, env, ctx)?;
                let i = emit_expr(idx, env, ctx)?;
                if !a.ty.is_array() {
                    return Err(CompileError::NotAnArray { ty: a.ty });
                }
                if !i.ty.is_int() {
                    return Err(CompileError::BadIndexType(i.ty));
                }
                if !index_is_proven(arr, idx, env) {
                    return Err(CompileError::IndexNotProven {
                        array: describe(arr),
                        index: describe(idx),
                    });
                }
                let v = emit_expr(val, env, ctx)?;
                let elem_ty = match a.ty {
                    Ty::U8Arr => Ty::U8,
                    Ty::StructArr(id) => Ty::Struct(id),
                    _ => unreachable!("is_array kontrol edildi"),
                };
                if v.ty != elem_ty {
                    return Err(CompileError::Mismatch {
                        left: elem_ty,
                        right: v.ty,
                    });
                }
                out.push_str(&format!("{pad}{}[{}] = {};\n", a.code, i.code, v.code));
            }
            Stmt::For {
                var,
                start,
                end,
                body,
            } => {
                if env.contains_key(var) {
                    return Err(CompileError::Redeclared(var.clone()));
                }
                let mut s = emit_expr(start, env, ctx)?;
                let mut e = emit_expr(end, env, ctx)?;
                if !s.ty.is_int() {
                    return Err(CompileError::BadLoopType(s.ty));
                }
                if !e.ty.is_int() {
                    return Err(CompileError::BadLoopType(e.ty));
                }
                // Rust'ta `0..a.len()` yaygın; başlangıç literalı i32, uzunluk u32.
                // Başlangıç aralığı diğer tarafın tipine sığıyorsa tipi ona çevir.
                if s.ty != e.ty {
                    let s_ty = s.ty;
                    let e_ty = e.ty;
                    let s_fits = s
                        .range
                        .map(|r| r.within(Range::of_ty(e_ty).unwrap()))
                        .unwrap_or(false);
                    if s_fits {
                        s.ty = e_ty;
                    } else {
                        let e_fits = e
                            .range
                            .map(|r| r.within(Range::of_ty(s_ty).unwrap()))
                            .unwrap_or(false);
                        if e_fits {
                            e.ty = s_ty;
                        } else {
                            return Err(CompileError::Mismatch {
                                left: s_ty,
                                right: e_ty,
                            });
                        }
                    }
                }
                let (sr, er) = (s.range.unwrap(), e.range.unwrap());
                // var in [start.lo, end.hi - 1]; end bir kez hesaplandığı için kanıt sağlam.
                let range = Range {
                    lo: sr.lo,
                    hi: (er.hi - 1).max(sr.lo),
                };
                // `for (i = 0; i < a.length; i++)` ise a[i] sınır içindedir.
                // Kanıt, a'nın değişmez (parametre/Let) ve uzunluğunun sabit olmasına dayanır.
                let bound_by = match end {
                    Expr::Len(inner) => match &**inner {
                        Expr::Var(arr)
                            if sr.lo >= 0 && env.get(arr).map(|v| !v.mutable).unwrap_or(false) =>
                        {
                            Some(arr.clone())
                        }
                        _ => None,
                    },
                    _ => None,
                };
                let pre = env.clone();
                out.push_str(&format!(
                    "{pad}for (let {var} = {}, {var}$e = {}; {var} < {var}$e; {var}++) {{\n",
                    s.code, e.code
                ));
                env.insert(
                    var.clone(),
                    VarInfo {
                        ty: s.ty,
                        range: Some(range),
                        mutable: false,
                        bound_by,
                    },
                );
                emit_block(body, env, ctx, indent + 1, out, loop_depth + 1)?;
                env.remove(var);
                let after = env.clone();
                *env = join_loop_env(&pre, &after);
                out.push_str(&format!("{pad}}}\n"));
            }
            Stmt::If { cond, then, else_ } => {
                let c = emit_expr(cond, env, ctx)?;
                if c.ty != Ty::Bool {
                    return Err(CompileError::ConditionNotBool(c.ty));
                }
                let pre = env.clone();
                let mut then_env = refine_cond(cond, true, env);
                let mut else_env = refine_cond(cond, false, env);

                out.push_str(&format!("{pad}if ({}) {{\n", c.code));
                let then_flow = emit_block(then, &mut then_env, ctx, indent + 1, out, loop_depth)?;
                let else_flow = if else_.is_empty() {
                    out.push_str(&format!("{pad}}}\n"));
                    Flow::NORMAL
                } else {
                    out.push_str(&format!("{pad}}} else {{\n"));
                    let flow = emit_block(else_, &mut else_env, ctx, indent + 1, out, loop_depth)?;
                    out.push_str(&format!("{pad}}}\n"));
                    flow
                };

                *env = merge_env(&pre, &then_env, &else_env, then_flow, else_flow);
                let flow = Flow {
                    falls_through: then_flow.falls_through || else_flow.falls_through,
                    returns: !then_flow.falls_through
                        && !else_flow.falls_through
                        && then_flow.returns
                        && else_flow.returns,
                };
                if !flow.falls_through {
                    return Ok(finish_block(flow, env, &before));
                }
            }
            Stmt::While { cond, body } => {
                let c = emit_expr(cond, env, ctx)?;
                if c.ty != Ty::Bool {
                    return Err(CompileError::ConditionNotBool(c.ty));
                }
                let pre = env.clone();
                let mut body_env = refine_cond(cond, true, env);
                out.push_str(&format!("{pad}while ({}) {{\n", c.code));
                emit_block(body, &mut body_env, ctx, indent + 1, out, loop_depth + 1)?;
                *env = join_loop_env(&pre, &body_env);
                out.push_str(&format!("{pad}}}\n"));
            }
            Stmt::Break => {
                if loop_depth == 0 {
                    return Err(CompileError::BreakOutsideLoop);
                }
                out.push_str(&format!("{pad}break;\n"));
                return Ok(finish_block(Flow::BREAK, env, &before));
            }
            Stmt::Continue => {
                if loop_depth == 0 {
                    return Err(CompileError::ContinueOutsideLoop);
                }
                out.push_str(&format!("{pad}continue;\n"));
                return Ok(finish_block(Flow::CONTINUE, env, &before));
            }
            Stmt::Return(e) => {
                let t = emit_expr(e, env, ctx)?;
                if t.ty != ctx.ret {
                    return Err(CompileError::ReturnMismatch {
                        expected: ctx.ret,
                        found: t.ty,
                    });
                }
                out.push_str(&format!("{pad}return {};\n", t.code));
                return Ok(finish_block(Flow::RETURN, env, &before));
            }
        }
    }

    env.retain(|k, _| before.contains(k));
    Ok(Flow::NORMAL)
}

fn emit_func(
    f: &Func,
    sigs: &Sigs,
    structs: &[StructDef],
    helpers: &Helpers,
) -> Result<String, CompileError> {
    let mut env: Env = HashMap::new();
    let mut out = String::new();

    let names: Vec<&str> = f.params.iter().map(|p| p.name.as_str()).collect();
    let kw = if f.exported {
        "export function"
    } else {
        "function"
    };
    out.push_str(&format!("{kw} {}({}) {{\n", f.name, names.join(", ")));

    for p in &f.params {
        if env.contains_key(&p.name) {
            return Err(CompileError::Redeclared(p.name.clone()));
        }
        let (guards, range) = if f.exported {
            param_prelude(p)?
        } else {
            (vec![], internal_param_range(p)?)
        };
        for g in guards {
            out.push_str(&g);
            out.push('\n');
        }
        env.insert(
            p.name.clone(),
            VarInfo {
                ty: p.ty,
                range,
                mutable: false,
                bound_by: None,
            },
        );
    }

    let ctx = Ctx {
        sigs,
        structs,
        ret: f.ret,
        helpers,
    };
    let flow = emit_block(&f.body, &mut env, &ctx, 1, &mut out, 0)?;
    if !flow.returns {
        return Err(CompileError::MissingReturn(f.name.clone()));
    }

    out.push_str("}\n");
    Ok(out)
}

pub fn emit_module(m: &Module) -> Result<String, CompileError> {
    let mut sigs = Sigs::new();
    for f in &m.funcs {
        if sigs.contains_key(&f.name) {
            return Err(CompileError::Redeclared(f.name.clone()));
        }
        sigs.insert(
            f.name.clone(),
            Sig {
                params: f.params.iter().map(|p| (p.ty, p.policy)).collect(),
                ret: f.ret,
                exported: f.exported,
            },
        );
    }
    let helpers = Helpers::default();
    let mut out = String::new();
    for f in &m.funcs {
        out.push_str(&emit_func(f, &sigs, &m.structs, &helpers)?);
        out.push('\n');
    }

    let mut prelude = String::new();
    if helpers.div.get() {
        prelude.push_str(DIV_HELPER);
    }
    if helpers.rem.get() {
        prelude.push_str(REM_HELPER);
    }
    if !prelude.is_empty() {
        prelude.push('\n');
    }
    Ok(format!("{prelude}{out}"))
}

pub fn emit_function(f: &Func) -> Result<String, CompileError> {
    emit_module(&Module {
        funcs: vec![f.clone()],
        structs: vec![],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add_fn(ty: Ty, policy: Policy) -> Func {
        Func::new_export(
            "f",
            vec![Param::new("a", ty, policy), Param::new("b", ty, policy)],
            ty,
            vec![Stmt::Return(Expr::bin(
                BinOp::Add,
                Expr::var("a"),
                Expr::var("b"),
            ))],
        )
    }

    #[test]
    fn u8_add_is_narrowed() {
        let js = emit_function(&add_fn(Ty::U8, Policy::Strict)).unwrap();
        assert!(js.contains("return ((a + b) & 255);"), "{js}");
    }

    #[test]
    fn i32_add_wraps_with_or_zero() {
        let js = emit_function(&add_fn(Ty::I32, Policy::Wrap)).unwrap();
        assert!(js.contains("return ((a + b) | 0);"), "{js}");
    }

    #[test]
    fn refinement_elides_narrowing() {
        let f = Func::new_export(
            "dbl",
            vec![Param::new("x", Ty::I32, Policy::Refine(0, 100))],
            Ty::I32,
            vec![Stmt::Return(Expr::bin(
                BinOp::Add,
                Expr::var("x"),
                Expr::var("x"),
            ))],
        );
        let js = emit_function(&f).unwrap();
        assert!(js.contains("return (x + x);"), "{js}");
    }

    #[test]
    fn i32_mul_uses_imul() {
        let f = Func::new_export(
            "m",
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
        let js = emit_function(&f).unwrap();
        assert!(js.contains("Math.imul(a, b)"), "{js}");
    }

    #[test]
    fn type_mismatch_is_error() {
        let f = Func::new_export(
            "bad",
            vec![
                Param::new("a", Ty::I32, Policy::Strict),
                Param::new("b", Ty::U8, Policy::Strict),
            ],
            Ty::I32,
            vec![Stmt::Return(Expr::bin(
                BinOp::Add,
                Expr::var("a"),
                Expr::var("b"),
            ))],
        );
        assert!(matches!(
            emit_function(&f),
            Err(CompileError::Mismatch { .. })
        ));
    }

    #[test]
    fn literal_out_of_range_is_error() {
        let f = Func::new_export(
            "lit",
            vec![],
            Ty::U8,
            vec![Stmt::Return(Expr::int(300, Ty::U8))],
        );
        assert!(matches!(
            emit_function(&f),
            Err(CompileError::LiteralOutOfRange { .. })
        ));
    }

    fn sum_to(n_policy: Policy) -> Func {
        Func::new_export(
            "sumTo",
            vec![Param::new("n", Ty::I32, n_policy)],
            Ty::I32,
            vec![
                Stmt::Var("acc".into(), Expr::int(0, Ty::I32)),
                Stmt::For {
                    var: "i".into(),
                    start: Expr::int(0, Ty::I32),
                    end: Expr::var("n"),
                    body: vec![Stmt::Assign(
                        "acc".into(),
                        Expr::bin(BinOp::Add, Expr::var("acc"), Expr::var("i")),
                    )],
                },
                Stmt::Return(Expr::var("acc")),
            ],
        )
    }

    #[test]
    fn loop_var_is_proven_accumulator_is_narrowed() {
        let js = emit_function(&sum_to(Policy::Refine(0, 1000))).unwrap();
        assert!(
            js.contains("for (let i = 0, i$e = n; i < i$e; i++) {"),
            "{js}"
        );
        assert!(js.contains("acc = ((acc + i) | 0);"), "{js}");
    }

    #[test]
    fn loop_var_range_enables_elision() {
        // i in [0, 999], i + i en fazla 1998: i32'ye sigar, daraltma yok.
        let f = Func::new_export(
            "g",
            vec![Param::new("n", Ty::I32, Policy::Refine(0, 1000))],
            Ty::I32,
            vec![
                Stmt::Var("acc".into(), Expr::int(0, Ty::I32)),
                Stmt::For {
                    var: "i".into(),
                    start: Expr::int(0, Ty::I32),
                    end: Expr::var("n"),
                    body: vec![
                        Stmt::Let(
                            "t".into(),
                            Expr::bin(BinOp::Add, Expr::var("i"), Expr::var("i")),
                        ),
                        Stmt::Assign("acc".into(), Expr::var("t")),
                    ],
                },
                Stmt::Return(Expr::var("acc")),
            ],
        );
        let js = emit_function(&f).unwrap();
        assert!(js.contains("let t = (i + i);"), "{js}");
    }

    #[test]
    fn loop_scoped_names_do_not_leak() {
        let f = Func::new_export(
            "leak",
            vec![],
            Ty::I32,
            vec![
                Stmt::For {
                    var: "i".into(),
                    start: Expr::int(0, Ty::I32),
                    end: Expr::int(3, Ty::I32),
                    body: vec![Stmt::Let("t".into(), Expr::int(1, Ty::I32))],
                },
                Stmt::Return(Expr::var("t")),
            ],
        );
        assert!(matches!(emit_function(&f), Err(CompileError::Unbound(_))));
    }

    #[test]
    fn assign_to_immutable_is_error() {
        let f = Func::new_export(
            "h",
            vec![Param::new("x", Ty::I32, Policy::Wrap)],
            Ty::I32,
            vec![
                Stmt::Assign("x".into(), Expr::int(1, Ty::I32)),
                Stmt::Return(Expr::var("x")),
            ],
        );
        assert!(matches!(
            emit_function(&f),
            Err(CompileError::NotMutable(_))
        ));
    }

    fn half_internal() -> Func {
        Func::new_internal(
            "half",
            vec![Param::new("x", Ty::I32, Policy::Refine(0, 10))],
            Ty::I32,
            vec![Stmt::Return(Expr::bin(
                BinOp::Shr,
                Expr::var("x"),
                Expr::int(1, Ty::I32),
            ))],
        )
    }

    #[test]
    fn internal_call_has_no_guards() {
        let caller = Func::new_export(
            "f",
            vec![],
            Ty::I32,
            vec![Stmt::Return(Expr::call(
                "half",
                vec![Expr::int(5, Ty::I32)],
            ))],
        );
        let js = emit_module(&Module {
            funcs: vec![half_internal(), caller],
            structs: vec![],
        })
        .unwrap();
        assert!(js.contains("function half(x) {"), "{js}");
        assert!(!js.contains("export function half"), "{js}");
        assert!(!js.contains("throw"), "{js}");
        assert!(js.contains("return half(5);"), "{js}");
    }

    #[test]
    fn unproven_refinement_at_call_is_error() {
        let caller = Func::new_export(
            "g",
            vec![Param::new("n", Ty::I32, Policy::Wrap)],
            Ty::I32,
            vec![Stmt::Return(Expr::call("half", vec![Expr::var("n")]))],
        );
        let r = emit_module(&Module {
            funcs: vec![half_internal(), caller],
            structs: vec![],
        });
        assert!(matches!(r, Err(CompileError::RefinementNotProven { .. })));
    }

    #[test]
    fn proven_refinement_via_caller_refine_is_ok() {
        let caller = Func::new_export(
            "g",
            vec![Param::new("n", Ty::I32, Policy::Refine(2, 8))],
            Ty::I32,
            vec![Stmt::Return(Expr::call("half", vec![Expr::var("n")]))],
        );
        assert!(emit_module(&Module {
            funcs: vec![half_internal(), caller],
            structs: vec![],
        })
        .is_ok());
    }

    #[test]
    fn call_to_exported_is_error() {
        let callee = add_fn(Ty::I32, Policy::Wrap);
        let caller = Func::new_export(
            "g",
            vec![],
            Ty::I32,
            vec![Stmt::Return(Expr::call(
                "f",
                vec![Expr::int(1, Ty::I32), Expr::int(2, Ty::I32)],
            ))],
        );
        let r = emit_module(&Module {
            funcs: vec![callee, caller],
            structs: vec![],
        });
        assert!(matches!(r, Err(CompileError::CallToExported(_))));
    }

    #[test]
    fn arity_mismatch_is_error() {
        let caller = Func::new_export(
            "g",
            vec![],
            Ty::I32,
            vec![Stmt::Return(Expr::call("half", vec![]))],
        );
        let r = emit_module(&Module {
            funcs: vec![half_internal(), caller],
            structs: vec![],
        });
        assert!(matches!(r, Err(CompileError::ArityMismatch { .. })));
    }

    fn point_structs() -> Vec<StructDef> {
        vec![StructDef::new("Point", &[("x", Ty::I32), ("y", Ty::I32)])]
    }

    fn u8_sum_fn() -> Func {
        Func::new_export(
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
        )
    }

    #[test]
    fn u8_array_sum_guard_and_proven_index() {
        let js = emit_function(&u8_sum_fn()).unwrap();
        assert!(js.contains("if (!(a instanceof Uint8Array))"), "{js}");
        assert!(
            js.contains("for (let i = 0, i$e = a.length; i < i$e; i++) {"),
            "{js}"
        );
        assert!(js.contains("s = ((s + a[i]) | 0);"), "{js}");
    }

    #[test]
    fn index_without_loop_bound_is_error() {
        let f = Func::new_export(
            "bad",
            vec![Param::new("a", Ty::U8Arr, Policy::Trusted)],
            Ty::U8,
            vec![Stmt::Return(Expr::index(
                Expr::var("a"),
                Expr::int(0, Ty::I32),
            ))],
        );
        assert!(matches!(
            emit_function(&f),
            Err(CompileError::IndexNotProven { .. })
        ));
    }

    fn sum_points_fn() -> Func {
        Func::new_export(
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
                                Expr::bin(
                                    BinOp::Add,
                                    Expr::var("s"),
                                    Expr::field(Expr::var("p"), "x"),
                                ),
                                Expr::field(Expr::var("p"), "y"),
                            ),
                        ),
                    ],
                },
                Stmt::Return(Expr::var("s")),
            ],
        )
    }

    #[test]
    fn struct_array_sum_has_no_guard_and_reads_fields() {
        let js = emit_module(&Module {
            funcs: vec![sum_points_fn()],
            structs: point_structs(),
        })
        .unwrap();
        assert!(js.contains("export function sumPoints(a) {"), "{js}");
        assert!(!js.contains("throw"), "{js}");
        assert!(js.contains("let p = a[i];"), "{js}");
        assert!(js.contains("s = ((((s + p.x) | 0) + p.y) | 0);"), "{js}");
    }

    #[test]
    fn struct_construction_keeps_field_order() {
        let f = Func::new_export(
            "mk",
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
        let js = emit_module(&Module {
            funcs: vec![f],
            structs: point_structs(),
        })
        .unwrap();
        assert!(js.contains("return { x: x, y: y };"), "{js}");
    }

    #[test]
    fn unknown_field_is_error() {
        let f = Func::new_export(
            "bad",
            vec![Param::new("p", Ty::Struct(0), Policy::Trusted)],
            Ty::I32,
            vec![Stmt::Return(Expr::field(Expr::var("p"), "z"))],
        );
        let r = emit_module(&Module {
            funcs: vec![f],
            structs: point_structs(),
        });
        assert!(matches!(r, Err(CompileError::UnknownField { .. })));
    }

    #[test]
    fn struct_boundary_requires_trusted() {
        let f = Func::new_export(
            "bad",
            vec![Param::new("a", Ty::StructArr(0), Policy::Strict)],
            Ty::I32,
            vec![Stmt::Return(Expr::int(0, Ty::I32))],
        );
        let r = emit_module(&Module {
            funcs: vec![f],
            structs: point_structs(),
        });
        assert!(matches!(
            r,
            Err(CompileError::UnsupportedBoundaryPolicy { .. })
        ));
    }

    #[test]
    fn u8_array_store_is_emitted() {
        let f = Func::new_export(
            "fill",
            vec![Param::new("a", Ty::U8Arr, Policy::Strict)],
            Ty::U8,
            vec![
                Stmt::For {
                    var: "i".into(),
                    start: Expr::int(0, Ty::U32),
                    end: Expr::len(Expr::var("a")),
                    body: vec![Stmt::index_set(
                        Expr::var("a"),
                        Expr::var("i"),
                        Expr::int(7, Ty::U8),
                    )],
                },
                Stmt::Return(Expr::int(0, Ty::U8)),
            ],
        );
        let js = emit_function(&f).unwrap();
        assert!(js.contains("a[i] = 7;"), "{js}");
    }

    #[test]
    fn u8_array_allocation_is_emitted() {
        let f = Func::new_export(
            "alloc",
            vec![Param::new("n", Ty::I32, Policy::Refine(0, 100))],
            Ty::U8Arr,
            vec![Stmt::Return(Expr::new_u8_arr(Expr::var("n")))],
        );
        let js = emit_function(&f).unwrap();
        assert!(js.contains("return new Uint8Array(n);"), "{js}");
    }

    #[test]
    fn u8_to_i32_cast_is_free() {
        let f = Func::new_export(
            "w",
            vec![Param::new("x", Ty::U8, Policy::Trusted)],
            Ty::I32,
            vec![Stmt::Return(Expr::cast(Expr::var("x"), Ty::I32))],
        );
        let js = emit_function(&f).unwrap();
        assert!(js.contains("return x;"), "{js}");
    }

    #[test]
    fn narrowing_cast_requires_range_proof() {
        let f = Func::new_export(
            "bad",
            vec![Param::new("x", Ty::I32, Policy::Wrap)],
            Ty::U8,
            vec![Stmt::Return(Expr::cast(Expr::var("x"), Ty::U8))],
        );
        assert!(matches!(
            emit_function(&f),
            Err(CompileError::BadCast { .. })
        ));
    }

    #[test]
    fn refined_int_can_narrow() {
        let f = Func::new_export(
            "n",
            vec![Param::new("x", Ty::I32, Policy::Refine(0, 100))],
            Ty::U8,
            vec![Stmt::Return(Expr::cast(Expr::var("x"), Ty::U8))],
        );
        let js = emit_function(&f).unwrap();
        assert!(js.contains("return x;"), "{js}");
    }

    #[test]
    fn struct_array_store_is_emitted() {
        let f = Func::new_export(
            "set",
            vec![Param::new("a", Ty::StructArr(0), Policy::Trusted)],
            Ty::I32,
            vec![
                Stmt::For {
                    var: "i".into(),
                    start: Expr::int(0, Ty::U32),
                    end: Expr::len(Expr::var("a")),
                    body: vec![Stmt::index_set(
                        Expr::var("a"),
                        Expr::var("i"),
                        Expr::new_struct(0, vec![Expr::int(1, Ty::I32), Expr::int(2, Ty::I32)]),
                    )],
                },
                Stmt::Return(Expr::int(0, Ty::I32)),
            ],
        );
        let js = emit_module(&Module {
            funcs: vec![f],
            structs: point_structs(),
        })
        .unwrap();
        assert!(js.contains("a[i] = { x: 1, y: 2 };"), "{js}");
    }

    #[test]
    fn for_start_type_is_widened_to_end_type() {
        let f = Func::new_export(
            "sum",
            vec![Param::new("a", Ty::U8Arr, Policy::Strict)],
            Ty::I32,
            vec![
                Stmt::Var("s".into(), Expr::int(0, Ty::I32)),
                Stmt::For {
                    var: "i".into(),
                    start: Expr::int(0, Ty::I32),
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
        let js = emit_function(&f).unwrap();
        assert!(
            js.contains("for (let i = 0, i$e = a.length; i < i$e; i++)"),
            "{js}"
        );
        assert!(js.contains("s = ((s + a[i]) | 0);"), "{js}");
    }

    #[test]
    fn if_guard_proves_index_and_both_branches_return() {
        let f = Func::new_export(
            "read",
            vec![
                Param::new("a", Ty::U8Arr, Policy::Strict),
                Param::new("i", Ty::U32, Policy::Wrap),
            ],
            Ty::U8,
            vec![Stmt::If {
                cond: Expr::bin(BinOp::Lt, Expr::var("i"), Expr::len(Expr::var("a"))),
                then: vec![Stmt::Return(Expr::index(Expr::var("a"), Expr::var("i")))],
                else_: vec![Stmt::Return(Expr::int(0, Ty::U8))],
            }],
        );
        let js = emit_function(&f).unwrap();
        assert!(js.contains("if ((i < a.length))"), "{js}");
        assert!(js.contains("return a[i];"), "{js}");
    }

    #[test]
    fn if_guard_with_lower_bound_proves_index() {
        let f = Func::new_export(
            "read",
            vec![
                Param::new("a", Ty::U8Arr, Policy::Strict),
                Param::new("i", Ty::U32, Policy::Wrap),
            ],
            Ty::U8,
            vec![Stmt::If {
                cond: Expr::bin(
                    BinOp::LogicalAnd,
                    Expr::bin(BinOp::Ge, Expr::var("i"), Expr::int(0, Ty::U32)),
                    Expr::bin(BinOp::Lt, Expr::var("i"), Expr::len(Expr::var("a"))),
                ),
                then: vec![Stmt::Return(Expr::index(Expr::var("a"), Expr::var("i")))],
                else_: vec![Stmt::Return(Expr::int(0, Ty::U8))],
            }],
        );
        let js = emit_function(&f).unwrap();
        assert!(js.contains("return a[i];"), "{js}");
    }

    #[test]
    fn else_branch_of_ge_guard_proves_index() {
        let f = Func::new_export(
            "read",
            vec![
                Param::new("a", Ty::U8Arr, Policy::Strict),
                Param::new("i", Ty::U32, Policy::Wrap),
            ],
            Ty::U8,
            vec![Stmt::If {
                cond: Expr::bin(BinOp::Ge, Expr::var("i"), Expr::len(Expr::var("a"))),
                then: vec![Stmt::Return(Expr::int(0, Ty::U8))],
                else_: vec![Stmt::Return(Expr::index(Expr::var("a"), Expr::var("i")))],
            }],
        );
        let js = emit_function(&f).unwrap();
        assert!(js.contains("return a[i];"), "{js}");
    }

    #[test]
    fn negated_guard_proves_index_in_else() {
        let f = Func::new_export(
            "read",
            vec![
                Param::new("a", Ty::U8Arr, Policy::Strict),
                Param::new("i", Ty::U32, Policy::Wrap),
            ],
            Ty::U8,
            vec![Stmt::If {
                cond: Expr::logical_not(Expr::bin(
                    BinOp::Lt,
                    Expr::var("i"),
                    Expr::len(Expr::var("a")),
                )),
                then: vec![Stmt::Return(Expr::int(0, Ty::U8))],
                else_: vec![Stmt::Return(Expr::index(Expr::var("a"), Expr::var("i")))],
            }],
        );
        let js = emit_function(&f).unwrap();
        assert!(js.contains("return a[i];"), "{js}");
    }

    #[test]
    fn guard_does_not_leak_after_if() {
        let f = Func::new_export(
            "bad",
            vec![Param::new("a", Ty::U8Arr, Policy::Strict)],
            Ty::U8,
            vec![
                Stmt::Var("i".into(), Expr::int(0, Ty::U32)),
                Stmt::If {
                    cond: Expr::bin(BinOp::Lt, Expr::var("i"), Expr::len(Expr::var("a"))),
                    then: vec![],
                    else_: vec![],
                },
                Stmt::index_set(Expr::var("a"), Expr::var("i"), Expr::int(1, Ty::U8)),
                Stmt::Return(Expr::int(0, Ty::U8)),
            ],
        );
        assert!(matches!(
            emit_function(&f),
            Err(CompileError::IndexNotProven { .. })
        ));
    }

    #[test]
    fn guard_survives_when_other_branch_returns() {
        let f = Func::new_export(
            "read",
            vec![Param::new("a", Ty::U8Arr, Policy::Strict)],
            Ty::U8,
            vec![
                Stmt::Var("i".into(), Expr::int(0, Ty::U32)),
                Stmt::If {
                    cond: Expr::bin(BinOp::Lt, Expr::var("i"), Expr::len(Expr::var("a"))),
                    then: vec![],
                    else_: vec![Stmt::Return(Expr::int(0, Ty::U8))],
                },
                Stmt::index_set(Expr::var("a"), Expr::var("i"), Expr::int(1, Ty::U8)),
                Stmt::Return(Expr::int(0, Ty::U8)),
            ],
        );
        let js = emit_function(&f).unwrap();
        assert!(js.contains("a[i] = 1;"), "{js}");
    }

    #[test]
    fn assignment_invalidates_guard_proof() {
        let f = Func::new_export(
            "bad",
            vec![Param::new("a", Ty::U8Arr, Policy::Strict)],
            Ty::U8,
            vec![
                Stmt::Var("i".into(), Expr::int(0, Ty::U32)),
                Stmt::If {
                    cond: Expr::bin(BinOp::Lt, Expr::var("i"), Expr::len(Expr::var("a"))),
                    then: vec![
                        Stmt::Assign("i".into(), Expr::int(0, Ty::U32)),
                        Stmt::index_set(Expr::var("a"), Expr::var("i"), Expr::int(1, Ty::U8)),
                    ],
                    else_: vec![Stmt::Return(Expr::int(0, Ty::U8))],
                },
                Stmt::Return(Expr::int(0, Ty::U8)),
            ],
        );
        assert!(matches!(
            emit_function(&f),
            Err(CompileError::IndexNotProven { .. })
        ));
    }

    #[test]
    fn while_body_assignment_invalidates_outer_guard() {
        let f = Func::new_export(
            "bad",
            vec![Param::new("a", Ty::U8Arr, Policy::Strict)],
            Ty::U8,
            vec![
                Stmt::Var("i".into(), Expr::int(0, Ty::U32)),
                Stmt::If {
                    cond: Expr::bin(BinOp::Lt, Expr::var("i"), Expr::len(Expr::var("a"))),
                    then: vec![
                        Stmt::While {
                            cond: Expr::bool(false),
                            body: vec![Stmt::Assign("i".into(), Expr::int(0, Ty::U32))],
                        },
                        Stmt::index_set(Expr::var("a"), Expr::var("i"), Expr::int(1, Ty::U8)),
                    ],
                    else_: vec![Stmt::Return(Expr::int(0, Ty::U8))],
                },
                Stmt::Return(Expr::int(0, Ty::U8)),
            ],
        );
        assert!(matches!(
            emit_function(&f),
            Err(CompileError::IndexNotProven { .. })
        ));
    }

    #[test]
    fn for_body_assignment_invalidates_outer_guard() {
        let f = Func::new_export(
            "bad",
            vec![Param::new("a", Ty::U8Arr, Policy::Strict)],
            Ty::U8,
            vec![
                Stmt::Var("i".into(), Expr::int(0, Ty::U32)),
                Stmt::If {
                    cond: Expr::bin(BinOp::Lt, Expr::var("i"), Expr::len(Expr::var("a"))),
                    then: vec![
                        Stmt::For {
                            var: "j".into(),
                            start: Expr::int(0, Ty::U32),
                            end: Expr::int(1, Ty::U32),
                            body: vec![Stmt::Assign("i".into(), Expr::int(0, Ty::U32))],
                        },
                        Stmt::index_set(Expr::var("a"), Expr::var("i"), Expr::int(1, Ty::U8)),
                    ],
                    else_: vec![Stmt::Return(Expr::int(0, Ty::U8))],
                },
                Stmt::Return(Expr::int(0, Ty::U8)),
            ],
        );
        assert!(matches!(
            emit_function(&f),
            Err(CompileError::IndexNotProven { .. })
        ));
    }

    #[test]
    fn break_and_continue_are_errors_outside_loops() {
        let break_fn = Func::new_export(
            "b",
            vec![],
            Ty::I32,
            vec![Stmt::Break, Stmt::Return(Expr::int(0, Ty::I32))],
        );
        assert!(matches!(
            emit_function(&break_fn),
            Err(CompileError::BreakOutsideLoop)
        ));

        let continue_fn = Func::new_export(
            "c",
            vec![],
            Ty::I32,
            vec![Stmt::Continue, Stmt::Return(Expr::int(0, Ty::I32))],
        );
        assert!(matches!(
            emit_function(&continue_fn),
            Err(CompileError::ContinueOutsideLoop)
        ));
    }

    #[test]
    fn break_and_continue_are_emitted_inside_loops() {
        let f = Func::new_export(
            "loops",
            vec![],
            Ty::I32,
            vec![
                Stmt::For {
                    var: "i".into(),
                    start: Expr::int(0, Ty::I32),
                    end: Expr::int(3, Ty::I32),
                    body: vec![Stmt::Break],
                },
                Stmt::For {
                    var: "i".into(),
                    start: Expr::int(0, Ty::I32),
                    end: Expr::int(3, Ty::I32),
                    body: vec![Stmt::Continue],
                },
                Stmt::Return(Expr::int(0, Ty::I32)),
            ],
        );
        let js = emit_function(&f).unwrap();
        assert!(js.contains("break;"), "{js}");
        assert!(js.contains("continue;"), "{js}");
    }

    #[test]
    fn if_and_while_conditions_must_be_bool() {
        let if_fn = Func::new_export(
            "bad_if",
            vec![],
            Ty::I32,
            vec![Stmt::If {
                cond: Expr::int(1, Ty::I32),
                then: vec![Stmt::Return(Expr::int(0, Ty::I32))],
                else_: vec![],
            }],
        );
        assert!(matches!(
            emit_function(&if_fn),
            Err(CompileError::ConditionNotBool(Ty::I32))
        ));

        let while_fn = Func::new_export(
            "bad_while",
            vec![],
            Ty::I32,
            vec![
                Stmt::While {
                    cond: Expr::int(1, Ty::I32),
                    body: vec![Stmt::Break],
                },
                Stmt::Return(Expr::int(0, Ty::I32)),
            ],
        );
        assert!(matches!(
            emit_function(&while_fn),
            Err(CompileError::ConditionNotBool(Ty::I32))
        ));
    }

    #[test]
    fn non_proven_divisor_uses_helper() {
        let f = Func::new_export(
            "div",
            vec![
                Param::new("a", Ty::I32, Policy::Strict),
                Param::new("b", Ty::I32, Policy::Strict),
            ],
            Ty::I32,
            vec![Stmt::Return(Expr::bin(
                BinOp::Div,
                Expr::var("a"),
                Expr::var("b"),
            ))],
        );
        let js = emit_function(&f).unwrap();
        assert!(js.contains("function $comet_div(a, b)"), "{js}");
        assert!(js.contains("return ($comet_div(a, b) | 0);"), "{js}");
    }

    #[test]
    fn proven_nonzero_divisor_elides_helper() {
        let f = Func::new_export(
            "div",
            vec![
                Param::new("a", Ty::I32, Policy::Strict),
                Param::new("b", Ty::I32, Policy::Refine(1, 10)),
            ],
            Ty::I32,
            vec![Stmt::Return(Expr::bin(
                BinOp::Div,
                Expr::var("a"),
                Expr::var("b"),
            ))],
        );
        let js = emit_function(&f).unwrap();
        assert!(!js.contains("$comet_div"), "{js}");
        assert!(js.contains("return ((a / b) | 0);"), "{js}");
    }

    #[test]
    fn nonzero_guard_elides_helper_for_unsigned() {
        let f = Func::new_export(
            "div",
            vec![
                Param::new("a", Ty::U32, Policy::Strict),
                Param::new("b", Ty::U32, Policy::Strict),
            ],
            Ty::U32,
            vec![Stmt::If {
                cond: Expr::bin(BinOp::Ne, Expr::var("b"), Expr::int(0, Ty::U32)),
                then: vec![Stmt::Return(Expr::bin(
                    BinOp::Div,
                    Expr::var("a"),
                    Expr::var("b"),
                ))],
                else_: vec![Stmt::Return(Expr::int(0, Ty::U32))],
            }],
        );
        let js = emit_function(&f).unwrap();
        assert!(!js.contains("$comet_div"), "{js}");
        assert!(js.contains("return ((a / b) >>> 0);"), "{js}");
    }

    #[test]
    fn constant_zero_divisor_is_error() {
        let f = Func::new_export(
            "div",
            vec![Param::new("a", Ty::I32, Policy::Strict)],
            Ty::I32,
            vec![Stmt::Return(Expr::bin(
                BinOp::Div,
                Expr::var("a"),
                Expr::int(0, Ty::I32),
            ))],
        );
        assert!(matches!(
            emit_function(&f),
            Err(CompileError::DivisionByZero)
        ));
    }

    #[test]
    fn remainder_uses_helper() {
        let f = Func::new_export(
            "rem",
            vec![
                Param::new("a", Ty::I32, Policy::Strict),
                Param::new("b", Ty::I32, Policy::Strict),
            ],
            Ty::I32,
            vec![Stmt::Return(Expr::bin(
                BinOp::Rem,
                Expr::var("a"),
                Expr::var("b"),
            ))],
        );
        let js = emit_function(&f).unwrap();
        assert!(js.contains("function $comet_rem(a, b)"), "{js}");
        assert!(js.contains("return ($comet_rem(a, b) | 0);"), "{js}");
    }

    #[test]
    fn if_without_else_falls_through() {
        let f = Func::new_export(
            "f",
            vec![Param::new("x", Ty::I32, Policy::Wrap)],
            Ty::I32,
            vec![
                Stmt::If {
                    cond: Expr::bin(BinOp::Lt, Expr::var("x"), Expr::int(1, Ty::I32)),
                    then: vec![Stmt::Return(Expr::int(0, Ty::I32))],
                    else_: vec![],
                },
                Stmt::Return(Expr::var("x")),
            ],
        );
        let js = emit_function(&f).unwrap();
        assert!(js.contains("if ((x < 1))"), "{js}");
        assert!(js.contains("return x;"), "{js}");
    }

    #[test]
    fn logical_not_is_emitted() {
        let f = Func::new_export(
            "not",
            vec![Param::new("b", Ty::Bool, Policy::Strict)],
            Ty::Bool,
            vec![Stmt::Return(Expr::logical_not(Expr::var("b")))],
        );
        let js = emit_function(&f).unwrap();
        assert!(js.contains("return (!b);"), "{js}");
    }
}
