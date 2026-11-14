//! Kisitli Rust sozdizimi on yuzu.
//!
//! Bu dilim yalnizca mevcut IR'nin ifade edebildigi yapilari kabul eder:
//! sabit duzenli struct'lar, skaler/typed array parametreleri, `let`,
//! atama, `for i in start..end`, indeks, alan, cast ve fonksiyon cagrisi.
//! `if`, `while`, `break`, `continue`, `match` ve `usize`/`i64` gibi tipler
//! henuz desteklenmez.

use std::collections::HashMap;
use std::fmt;

use proc_macro2::Span;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Attribute, Block, Expr as SynExpr, FnArg, Item, ItemFn, ItemStruct, Lit, LitFloat, LitInt,
    Member, Meta, Pat, RangeLimits, ReturnType, Safety, Stmt as SynStmt, Token, Type, UnOp,
    Visibility,
};

use crate::ir::{BinOp, Expr, Func, Module, Param, Policy, Stmt, StructDef};
use crate::types::Ty;

#[derive(Debug, Clone)]
pub struct FrontendError {
    pub message: String,
    pub line: usize,
    pub column: usize,
}

impl FrontendError {
    fn at(span: Span, message: impl Into<String>) -> FrontendError {
        let start = span.start();
        FrontendError {
            message: message.into(),
            line: start.line,
            column: start.column + 1,
        }
    }

    fn from_syn(error: syn::Error) -> FrontendError {
        FrontendError::at(error.span(), error.to_string())
    }
}

impl fmt::Display for FrontendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "satir {}, sutun {}: {}",
            self.line, self.column, self.message
        )
    }
}

impl std::error::Error for FrontendError {}

struct LowerCtx<'a> {
    struct_ids: &'a HashMap<String, u32>,
    structs: &'a [StructDef],
    sigs: &'a HashMap<String, (Vec<Ty>, Ty)>,
    ret: Ty,
}

#[derive(Clone, Copy)]
enum PolicyAttr {
    Wrap,
    Trusted,
    Refine(i128, i128),
}

pub fn parse_module(source: &str) -> Result<Module, FrontendError> {
    let file = syn::parse_file(source).map_err(FrontendError::from_syn)?;
    lower_file(&file)
}

fn lower_file(file: &syn::File) -> Result<Module, FrontendError> {
    let mut structs = Vec::new();
    let mut struct_ids = HashMap::new();

    for item in &file.items {
        if let Item::Struct(item) = item {
            let (name, def) = lower_struct(item, &struct_ids)?;
            if struct_ids.contains_key(&name) {
                return Err(FrontendError::at(
                    item.ident.span(),
                    format!("struct zaten tanimli: {name}"),
                ));
            }
            let id = structs.len() as u32;
            struct_ids.insert(name, id);
            structs.push(def);
        }
    }

    let mut sigs = HashMap::new();
    for item in &file.items {
        if let Item::Fn(item) = item {
            let (name, params, ret) = lower_signature(item, &struct_ids)?;
            sigs.insert(name, (params, ret));
        }
    }

    let mut funcs = Vec::new();
    for item in &file.items {
        match item {
            Item::Struct(_) => {}
            Item::Fn(item) => {
                funcs.push(lower_func(item, &struct_ids, &structs, &sigs)?);
            }
            other => {
                return Err(FrontendError::at(
                    other.span(),
                    "desteklenmeyen oge; yalnizca struct ve fn kabul edilir",
                ));
            }
        }
    }

    Ok(Module { funcs, structs })
}

fn lower_struct(
    item: &ItemStruct,
    struct_ids: &HashMap<String, u32>,
) -> Result<(String, StructDef), FrontendError> {
    if !item.generics.params.is_empty() || item.generics.where_clause.is_some() {
        return Err(FrontendError::at(
            item.ident.span(),
            "generic struct desteklenmiyor",
        ));
    }
    for attr in &item.attrs {
        if comet_attr_name(attr)?.is_some() {
            return Err(FrontendError::at(
                attr.span(),
                "struct uzerinde comet attribute desteklenmiyor",
            ));
        }
    }

    let named = match &item.fields {
        syn::Fields::Named(named) => &named.named,
        _ => {
            return Err(FrontendError::at(
                item.ident.span(),
                "yalnizca isimli alanlari olan struct destekleniyor",
            ));
        }
    };

    let mut fields: Vec<(String, Ty)> = Vec::new();
    for field in named {
        for attr in &field.attrs {
            if comet_attr_name(attr)?.is_some() {
                return Err(FrontendError::at(
                    attr.span(),
                    "struct alaninda comet attribute desteklenmiyor",
                ));
            }
        }
        let Some(ident) = &field.ident else {
            return Err(FrontendError::at(
                field.span(),
                "struct alaninin ismi olmali",
            ));
        };
        let name = ident.to_string();
        if fields.iter().any(|(existing, _)| existing == &name) {
            return Err(FrontendError::at(
                ident.span(),
                format!("struct alani iki kez tanimli: {name}"),
            ));
        }
        let ty = lower_ty(&field.ty, struct_ids)?;
        fields.push((name, ty));
    }

    let name = item.ident.to_string();
    Ok((name.clone(), StructDef { name, fields }))
}

fn lower_signature(
    item: &ItemFn,
    struct_ids: &HashMap<String, u32>,
) -> Result<(String, Vec<Ty>, Ty), FrontendError> {
    check_fn_modifiers(item)?;
    let ret = match &item.sig.output {
        ReturnType::Type(_, ty) => lower_ty(ty, struct_ids)?,
        ReturnType::Default => {
            return Err(FrontendError::at(
                item.sig.ident.span(),
                "donus tipi gerekli; birim donus desteklenmiyor",
            ));
        }
    };

    let mut params = Vec::new();
    for input in &item.sig.inputs {
        let FnArg::Typed(typed) = input else {
            return Err(FrontendError::at(
                input.span(),
                "self parametresi desteklenmiyor",
            ));
        };
        params.push(lower_ty(&typed.ty, struct_ids)?);
    }

    Ok((item.sig.ident.to_string(), params, ret))
}

fn lower_func(
    item: &ItemFn,
    struct_ids: &HashMap<String, u32>,
    structs: &[StructDef],
    sigs: &HashMap<String, (Vec<Ty>, Ty)>,
) -> Result<Func, FrontendError> {
    check_fn_modifiers(item)?;

    let exported = match &item.vis {
        Visibility::Public(_) => true,
        Visibility::Inherited => false,
        _ => {
            return Err(FrontendError::at(
                item.vis.span(),
                "yalnizca pub veya ozel fonksiyon destekleniyor",
            ));
        }
    };

    let policy_attr = parse_policy(&item.attrs)?;
    let ret = match &item.sig.output {
        ReturnType::Type(_, ty) => lower_ty(ty, struct_ids)?,
        ReturnType::Default => {
            return Err(FrontendError::at(
                item.sig.ident.span(),
                "donus tipi gerekli; birim donus desteklenmiyor",
            ));
        }
    };

    let mut params = Vec::new();
    for input in &item.sig.inputs {
        let FnArg::Typed(typed) = input else {
            return Err(FrontendError::at(
                input.span(),
                "self parametresi desteklenmiyor",
            ));
        };
        for attr in &typed.attrs {
            if comet_attr_name(attr)?.is_some() {
                return Err(FrontendError::at(
                    attr.span(),
                    "parametre bazli comet attribute bu dilimde desteklenmiyor",
                ));
            }
        }
        let (name, mutable, annotation) = pattern_binding(&typed.pat)?;
        if mutable {
            return Err(FrontendError::at(
                typed.pat.span(),
                "mut parametre desteklenmiyor; parametreler degismezdir",
            ));
        }
        if annotation.is_some() {
            return Err(FrontendError::at(
                typed.pat.span(),
                "parametre pattern'inde tip anotasyonu desteklenmiyor",
            ));
        }

        let ty = lower_ty(&typed.ty, struct_ids)?;
        let policy = match policy_attr {
            None => {
                if exported {
                    Policy::Strict
                } else {
                    Policy::Trusted
                }
            }
            Some(PolicyAttr::Wrap) => Policy::Wrap,
            Some(PolicyAttr::Trusted) => Policy::Trusted,
            Some(PolicyAttr::Refine(lo, hi)) => {
                if item.sig.inputs.len() != 1 {
                    return Err(FrontendError::at(
                        item.sig.ident.span(),
                        "refine yalnizca tek parametreli fonksiyonlarda destekleniyor",
                    ));
                }
                if !ty.is_int() {
                    return Err(FrontendError::at(
                        typed.ty.span(),
                        "refine yalnizca tam sayi parametrelerde destekleniyor",
                    ));
                }
                Policy::Refine(lo, hi)
            }
        };
        params.push(Param::new(&name, ty, policy));
    }

    let ctx = LowerCtx {
        struct_ids,
        structs,
        sigs,
        ret,
    };
    let body = lower_block(&item.block, &ctx, true)?;
    let name = item.sig.ident.to_string();
    Ok(if exported {
        Func::new_export(&name, params, ret, body)
    } else {
        Func::new_internal(&name, params, ret, body)
    })
}

fn check_fn_modifiers(item: &ItemFn) -> Result<(), FrontendError> {
    if item.sig.constness.is_some() {
        return Err(FrontendError::at(
            item.sig.ident.span(),
            "const fn desteklenmiyor",
        ));
    }
    if item.sig.asyncness.is_some() {
        return Err(FrontendError::at(
            item.sig.ident.span(),
            "async fn desteklenmiyor",
        ));
    }
    if item.sig.abi.is_some() {
        return Err(FrontendError::at(
            item.sig.ident.span(),
            "extern fn desteklenmiyor",
        ));
    }
    if !matches!(item.sig.safety, Safety::Default) {
        return Err(FrontendError::at(
            item.sig.ident.span(),
            "unsafe/safe fn desteklenmiyor",
        ));
    }
    if !item.sig.generics.params.is_empty() || item.sig.generics.where_clause.is_some() {
        return Err(FrontendError::at(
            item.sig.ident.span(),
            "generic fonksiyon desteklenmiyor",
        ));
    }
    if item.modifiers.defaultness.is_some() {
        return Err(FrontendError::at(
            item.sig.ident.span(),
            "default fn desteklenmiyor",
        ));
    }
    if item.sig.variadic.is_some() {
        return Err(FrontendError::at(
            item.sig.ident.span(),
            "variadic fonksiyon desteklenmiyor",
        ));
    }
    if item.sig.receiver().is_some() {
        return Err(FrontendError::at(
            item.sig.ident.span(),
            "self parametresi desteklenmiyor",
        ));
    }
    Ok(())
}

fn lower_ty(ty: &Type, struct_ids: &HashMap<String, u32>) -> Result<Ty, FrontendError> {
    match ty {
        Type::Paren(inner) => lower_ty(&inner.elem, struct_ids),
        Type::Group(inner) => lower_ty(&inner.elem, struct_ids),
        Type::Path(path) => {
            if path.qself.is_some() {
                return Err(FrontendError::at(
                    ty.span(),
                    "qualified type desteklenmiyor",
                ));
            }
            let Some(ident) = path.path.get_ident() else {
                return Err(FrontendError::at(
                    ty.span(),
                    "generic veya cok parcali tip desteklenmiyor",
                ));
            };
            match ident.to_string().as_str() {
                "i8" => Ok(Ty::I8),
                "i16" => Ok(Ty::I16),
                "i32" => Ok(Ty::I32),
                "u8" => Ok(Ty::U8),
                "u16" => Ok(Ty::U16),
                "u32" => Ok(Ty::U32),
                "f32" => Ok(Ty::F32),
                "f64" => Ok(Ty::F64),
                "bool" => Ok(Ty::Bool),
                "usize" | "isize" => Err(FrontendError::at(
                    ty.span(),
                    "usize/isize bu dilimde yok; u32 veya i32 kullanin",
                )),
                "i64" | "u64" | "i128" | "u128" => Err(FrontendError::at(
                    ty.span(),
                    "64/128 bit tam sayi tipleri bu dilimde yok",
                )),
                name => struct_ids
                    .get(name)
                    .copied()
                    .map(Ty::Struct)
                    .ok_or_else(|| FrontendError::at(ty.span(), format!("bilinmeyen tip: {name}"))),
            }
        }
        Type::Reference(reference) => {
            if reference.mutability.is_some() {
                return Err(FrontendError::at(
                    ty.span(),
                    "&mut referanslar bu dilimde desteklenmiyor",
                ));
            }
            let Type::Slice(slice) = &*reference.elem else {
                return Err(FrontendError::at(
                    ty.span(),
                    "yalnizca &[u8] ve &[Struct] destekleniyor",
                ));
            };
            match lower_ty(&slice.elem, struct_ids)? {
                Ty::U8 => Ok(Ty::U8Arr),
                Ty::Struct(id) => Ok(Ty::StructArr(id)),
                _ => Err(FrontendError::at(
                    ty.span(),
                    "dizi elemani yalnizca u8 veya struct olabilir",
                )),
            }
        }
        _ => Err(FrontendError::at(
            ty.span(),
            "desteklenmeyen tip; skaler, struct, &[u8] veya &[Struct] kullanin",
        )),
    }
}

fn parse_policy(attrs: &[Attribute]) -> Result<Option<PolicyAttr>, FrontendError> {
    let mut found = None;
    for attr in attrs {
        let Some(name) = comet_attr_name(attr)? else {
            continue;
        };
        let policy = match name.as_str() {
            "wrap" => {
                expect_no_args(attr)?;
                PolicyAttr::Wrap
            }
            "trusted" => {
                expect_no_args(attr)?;
                PolicyAttr::Trusted
            }
            "refine" => {
                let args = attr
                    .parse_args_with(Punctuated::<LitInt, Token![,]>::parse_terminated)
                    .map_err(FrontendError::from_syn)?;
                let mut iter = args.iter();
                let Some(lo) = iter.next() else {
                    return Err(FrontendError::at(
                        attr.span(),
                        "#[comet::refine(lo, hi)] iki tam sayi bekler",
                    ));
                };
                let Some(hi) = iter.next() else {
                    return Err(FrontendError::at(
                        attr.span(),
                        "#[comet::refine(lo, hi)] iki tam sayi bekler",
                    ));
                };
                if iter.next().is_some() {
                    return Err(FrontendError::at(
                        attr.span(),
                        "#[comet::refine(lo, hi)] yalnizca iki tam sayi alir",
                    ));
                }
                let lo = lo.base10_parse::<i128>().map_err(FrontendError::from_syn)?;
                let hi = hi.base10_parse::<i128>().map_err(FrontendError::from_syn)?;
                PolicyAttr::Refine(lo, hi)
            }
            other => {
                return Err(FrontendError::at(
                    attr.span(),
                    format!("bilinmeyen comet attribute: {other}"),
                ));
            }
        };
        if found.replace(policy).is_some() {
            return Err(FrontendError::at(
                attr.span(),
                "birden fazla comet politika attribute'u kullanilamaz",
            ));
        }
    }
    Ok(found)
}

fn comet_attr_name(attr: &Attribute) -> Result<Option<String>, FrontendError> {
    let path = attr.path();
    let Some(first) = path.segments.first() else {
        return Ok(None);
    };
    if first.ident != "comet" {
        return Ok(None);
    }
    if path.segments.len() != 2 {
        return Err(FrontendError::at(
            attr.span(),
            "comet attribute formati: #[comet::wrap]",
        ));
    }
    Ok(path
        .segments
        .iter()
        .nth(1)
        .map(|segment| segment.ident.to_string()))
}

fn expect_no_args(attr: &Attribute) -> Result<(), FrontendError> {
    if matches!(&attr.meta, Meta::Path(_)) {
        Ok(())
    } else {
        Err(FrontendError::at(
            attr.span(),
            "bu comet attribute'u arguman almaz",
        ))
    }
}

fn lower_block(
    block: &Block,
    ctx: &LowerCtx,
    function_body: bool,
) -> Result<Vec<Stmt>, FrontendError> {
    let mut out = Vec::new();
    for (index, stmt) in block.stmts.iter().enumerate() {
        match stmt {
            SynStmt::Local(local) => out.push(lower_local(local, ctx)?),
            SynStmt::Item(item) => {
                return Err(FrontendError::at(
                    item.span(),
                    "blok icinde oge tanimi desteklenmiyor",
                ));
            }
            SynStmt::Macro(mac) => {
                return Err(FrontendError::at(
                    mac.span(),
                    "makro cagrisi desteklenmiyor",
                ));
            }
            SynStmt::Expr(expr, semi) => {
                if let SynExpr::Return(ret) = expr {
                    out.push(lower_return(ret, ctx)?);
                    continue;
                }
                match expr {
                    SynExpr::ForLoop(loop_expr) => {
                        out.push(lower_for(loop_expr, ctx)?);
                        continue;
                    }
                    SynExpr::While(_) => {
                        return Err(FrontendError::at(
                            expr.span(),
                            "while bu dilimde desteklenmiyor",
                        ));
                    }
                    SynExpr::Loop(_) => {
                        return Err(FrontendError::at(
                            expr.span(),
                            "loop bu dilimde desteklenmiyor",
                        ));
                    }
                    SynExpr::If(_) => {
                        return Err(FrontendError::at(
                            expr.span(),
                            "if/else bu dilimde desteklenmiyor",
                        ));
                    }
                    SynExpr::Match(_) => {
                        return Err(FrontendError::at(
                            expr.span(),
                            "match bu dilimde desteklenmiyor",
                        ));
                    }
                    _ => {}
                }

                let is_last = index + 1 == block.stmts.len();
                if function_body && is_last && semi.is_none() {
                    let value = lower_expr(expr, ctx, Some(ctx.ret))?;
                    out.push(Stmt::Return(value));
                } else if semi.is_some() {
                    out.push(lower_expr_stmt(expr, ctx)?);
                } else {
                    return Err(FrontendError::at(
                        expr.span(),
                        "blok sonundaki ifade yalnizca fonksiyon govdesinde kullanilabilir",
                    ));
                }
            }
        }
    }
    Ok(out)
}

fn lower_local(local: &syn::Local, ctx: &LowerCtx) -> Result<Stmt, FrontendError> {
    let Some(init) = &local.init else {
        return Err(FrontendError::at(
            local.span(),
            "let baglamasi baslangic degeri gerektirir",
        ));
    };
    if init.diverge.is_some() {
        return Err(FrontendError::at(
            local.span(),
            "let ... else desteklenmiyor",
        ));
    }

    let (name, mutable, annotation) = pattern_binding(&local.pat)?;
    let expected = annotation
        .map(|ty| lower_ty(ty, ctx.struct_ids))
        .transpose()?;
    let mut value = lower_expr(&init.expr, ctx, expected)?;
    if let Some(ty) = expected {
        value = Expr::cast(value, ty);
    }

    Ok(if mutable {
        Stmt::Var(name, value)
    } else {
        Stmt::Let(name, value)
    })
}

fn lower_for(loop_expr: &syn::ExprForLoop, ctx: &LowerCtx) -> Result<Stmt, FrontendError> {
    if loop_expr.label.is_some() {
        return Err(FrontendError::at(
            loop_expr.label.span(),
            "etiketli for desteklenmiyor",
        ));
    }
    let (var, mutable, annotation) = pattern_binding(&loop_expr.pat)?;
    if mutable {
        return Err(FrontendError::at(
            loop_expr.pat.span(),
            "for degiskeni mut olamaz",
        ));
    }
    if annotation.is_some() {
        return Err(FrontendError::at(
            loop_expr.pat.span(),
            "for degiskeninde tip anotasyonu desteklenmiyor",
        ));
    }

    let SynExpr::Range(range) = &*loop_expr.expr else {
        return Err(FrontendError::at(
            loop_expr.expr.span(),
            "for yalnizca start..end araligini destekler",
        ));
    };
    if !matches!(range.limits, RangeLimits::HalfOpen(_)) {
        return Err(FrontendError::at(
            loop_expr.expr.span(),
            "for araligi yalnizca .. (disarida birakan) olabilir",
        ));
    }
    let Some(start) = &range.start else {
        return Err(FrontendError::at(
            loop_expr.expr.span(),
            "for araliginin baslangici gerekli",
        ));
    };
    let Some(end) = &range.end else {
        return Err(FrontendError::at(
            loop_expr.expr.span(),
            "for araliginin sonu gerekli",
        ));
    };

    let start = lower_expr(start, ctx, None)?;
    let end = lower_expr(end, ctx, None)?;
    let body = lower_block(&loop_expr.body, ctx, false)?;
    Ok(Stmt::For {
        var,
        start,
        end,
        body,
    })
}

fn lower_expr_stmt(expr: &SynExpr, ctx: &LowerCtx) -> Result<Stmt, FrontendError> {
    match expr {
        SynExpr::Return(ret) => lower_return(ret, ctx),
        SynExpr::Assign(assign) => lower_assign(assign, ctx),
        SynExpr::Binary(binary) if is_assign_op(&binary.op) => lower_compound_assign(binary, ctx),
        SynExpr::Break(_) => Err(FrontendError::at(
            expr.span(),
            "break bu dilimde desteklenmiyor",
        )),
        SynExpr::Continue(_) => Err(FrontendError::at(
            expr.span(),
            "continue bu dilimde desteklenmiyor",
        )),
        _ => Err(FrontendError::at(
            expr.span(),
            "statement olarak yalnizca atama, return ve for destekleniyor",
        )),
    }
}

fn lower_return(ret: &syn::ExprReturn, ctx: &LowerCtx) -> Result<Stmt, FrontendError> {
    let Some(value) = &ret.expr else {
        return Err(FrontendError::at(ret.span(), "return bir deger dondurmeli"));
    };
    let value = lower_expr(value, ctx, Some(ctx.ret))?;
    Ok(Stmt::Return(value))
}

fn lower_assign(assign: &syn::ExprAssign, ctx: &LowerCtx) -> Result<Stmt, FrontendError> {
    match &*assign.left {
        SynExpr::Path(path) => {
            let name = path_ident(path)?;
            let value = lower_expr(&assign.right, ctx, None)?;
            Ok(Stmt::Assign(name, value))
        }
        SynExpr::Index(index) => {
            let array = lower_expr(&index.expr, ctx, None)?;
            let index = lower_expr(&index.index, ctx, None)?;
            let value = lower_expr(&assign.right, ctx, None)?;
            Ok(Stmt::index_set(array, index, value))
        }
        other => Err(FrontendError::at(
            other.span(),
            "atama hedefi yalnizca basit isim veya dizi elemani olabilir",
        )),
    }
}

fn lower_compound_assign(binary: &syn::ExprBinary, ctx: &LowerCtx) -> Result<Stmt, FrontendError> {
    let op = match &binary.op {
        syn::BinOp::AddAssign(_) => BinOp::Add,
        syn::BinOp::SubAssign(_) => BinOp::Sub,
        syn::BinOp::MulAssign(_) => BinOp::Mul,
        syn::BinOp::BitAndAssign(_) => BinOp::And,
        syn::BinOp::BitOrAssign(_) => BinOp::Or,
        syn::BinOp::BitXorAssign(_) => BinOp::Xor,
        syn::BinOp::ShlAssign(_) => BinOp::Shl,
        syn::BinOp::ShrAssign(_) => BinOp::Shr,
        syn::BinOp::DivAssign(_) | syn::BinOp::RemAssign(_) => {
            return Err(FrontendError::at(
                binary.span(),
                "bilesik bolme/mod bu dilimde desteklenmiyor",
            ));
        }
        _ => {
            return Err(FrontendError::at(
                binary.span(),
                "desteklenmeyen bilesik atama",
            ));
        }
    };

    let SynExpr::Path(path) = &*binary.left else {
        return Err(FrontendError::at(
            binary.left.span(),
            "bilesik atama yalnizca basit degiskende destekleniyor",
        ));
    };
    let name = path_ident(path)?;
    let value = lower_expr(&binary.right, ctx, None)?;
    Ok(Stmt::Assign(
        name.clone(),
        Expr::bin(op, Expr::var(&name), value),
    ))
}

fn lower_expr(expr: &SynExpr, ctx: &LowerCtx, expected: Option<Ty>) -> Result<Expr, FrontendError> {
    match expr {
        SynExpr::Lit(lit) => lower_lit(&lit.lit, expected),
        SynExpr::Path(path) => lower_path(path),
        SynExpr::Paren(paren) => lower_expr(&paren.expr, ctx, expected),
        SynExpr::Group(group) => lower_expr(&group.expr, ctx, expected),
        SynExpr::Binary(binary) => lower_binary(binary, ctx, expected),
        SynExpr::Unary(unary) => lower_unary(unary, expected),
        SynExpr::Cast(cast) => {
            let ty = lower_ty(&cast.ty, ctx.struct_ids)?;
            let value = lower_expr(&cast.expr, ctx, Some(ty))?;
            Ok(Expr::cast(value, ty))
        }
        SynExpr::Call(call) => lower_call(call, ctx),
        SynExpr::MethodCall(method) => lower_method_call(method, ctx),
        SynExpr::Index(index) => {
            let array = lower_expr(&index.expr, ctx, None)?;
            let index = lower_expr(&index.index, ctx, None)?;
            Ok(Expr::index(array, index))
        }
        SynExpr::Field(field) => {
            let base = lower_expr(&field.base, ctx, None)?;
            let Member::Named(name) = &field.member else {
                return Err(FrontendError::at(
                    field.member.span(),
                    "yalnizca isimli alan erisimi destekleniyor",
                ));
            };
            Ok(Expr::field(base, &name.to_string()))
        }
        SynExpr::Struct(struct_expr) => lower_struct_lit(struct_expr, ctx, expected),
        SynExpr::Return(_) => Err(FrontendError::at(
            expr.span(),
            "return yalnizca statement olarak kullanilabilir",
        )),
        SynExpr::Range(_) => Err(FrontendError::at(
            expr.span(),
            "aralik yalnizca for dongusunde kullanilabilir",
        )),
        SynExpr::If(_) => Err(FrontendError::at(
            expr.span(),
            "if/else bu dilimde desteklenmiyor",
        )),
        SynExpr::While(_) => Err(FrontendError::at(
            expr.span(),
            "while bu dilimde desteklenmiyor",
        )),
        SynExpr::Loop(_) => Err(FrontendError::at(
            expr.span(),
            "loop bu dilimde desteklenmiyor",
        )),
        SynExpr::Match(_) => Err(FrontendError::at(
            expr.span(),
            "match bu dilimde desteklenmiyor",
        )),
        SynExpr::Break(_) => Err(FrontendError::at(
            expr.span(),
            "break bu dilimde desteklenmiyor",
        )),
        SynExpr::Continue(_) => Err(FrontendError::at(
            expr.span(),
            "continue bu dilimde desteklenmiyor",
        )),
        _ => Err(FrontendError::at(expr.span(), "desteklenmeyen ifade")),
    }
}

fn lower_path(path: &syn::ExprPath) -> Result<Expr, FrontendError> {
    if path.qself.is_some() {
        return Err(FrontendError::at(
            path.span(),
            "qualified path desteklenmiyor",
        ));
    }
    let Some(ident) = path.path.get_ident() else {
        return Err(FrontendError::at(
            path.span(),
            "yalnizca basit isimler destekleniyor",
        ));
    };
    Ok(Expr::var(&ident.to_string()))
}

fn path_ident(path: &syn::ExprPath) -> Result<String, FrontendError> {
    if path.qself.is_some() {
        return Err(FrontendError::at(
            path.span(),
            "qualified path desteklenmiyor",
        ));
    }
    path.path
        .get_ident()
        .map(|ident| ident.to_string())
        .ok_or_else(|| FrontendError::at(path.span(), "yalnizca basit isimler destekleniyor"))
}

fn lower_lit(lit: &Lit, expected: Option<Ty>) -> Result<Expr, FrontendError> {
    match lit {
        Lit::Int(int) => {
            let (value, ty) = lower_int_lit(int, expected)?;
            Ok(Expr::Int(value, ty))
        }
        Lit::Float(float) => {
            let (value, ty) = lower_float_lit(float, expected)?;
            Ok(Expr::Float(value, ty))
        }
        Lit::Bool(value) => Ok(Expr::bool(value.value)),
        _ => Err(FrontendError::at(
            lit.span(),
            "bu literal tipi desteklenmiyor",
        )),
    }
}

fn lower_int_lit(lit: &LitInt, expected: Option<Ty>) -> Result<(i128, Ty), FrontendError> {
    let suffix = lit.suffix();
    let ty = if suffix.is_empty() {
        match expected {
            Some(ty) if ty.is_int() => ty,
            _ => Ty::I32,
        }
    } else {
        match suffix {
            "i8" => Ty::I8,
            "i16" => Ty::I16,
            "i32" => Ty::I32,
            "u8" => Ty::U8,
            "u16" => Ty::U16,
            "u32" => Ty::U32,
            "usize" | "isize" => {
                return Err(FrontendError::at(
                    lit.span(),
                    "usize/isize literal bu dilimde desteklenmiyor",
                ));
            }
            other => {
                return Err(FrontendError::at(
                    lit.span(),
                    format!("desteklenmeyen tam sayi soneki: {other}"),
                ));
            }
        }
    };
    let value = lit
        .base10_parse::<i128>()
        .map_err(FrontendError::from_syn)?;
    Ok((value, ty))
}

fn lower_float_lit(lit: &LitFloat, expected: Option<Ty>) -> Result<(f64, Ty), FrontendError> {
    let suffix = lit.suffix();
    let ty = if suffix.is_empty() {
        match expected {
            Some(ty) if ty.is_float() => ty,
            _ => Ty::F64,
        }
    } else {
        match suffix {
            "f32" => Ty::F32,
            "f64" => Ty::F64,
            other => {
                return Err(FrontendError::at(
                    lit.span(),
                    format!("desteklenmeyen ondalik soneki: {other}"),
                ));
            }
        }
    };
    let value = lit.base10_parse::<f64>().map_err(FrontendError::from_syn)?;
    Ok((value, ty))
}

fn lower_binary(
    binary: &syn::ExprBinary,
    ctx: &LowerCtx,
    expected: Option<Ty>,
) -> Result<Expr, FrontendError> {
    if is_assign_op(&binary.op) {
        return Err(FrontendError::at(
            binary.span(),
            "bilesik atama yalnizca statement olarak kullanilabilir",
        ));
    }
    let (op, is_comparison) = map_binop(&binary.op, binary.span())?;
    let expected = if is_comparison { None } else { expected };
    let left = lower_expr(&binary.left, ctx, expected)?;
    let right = lower_expr(&binary.right, ctx, expected)?;
    Ok(Expr::bin(op, left, right))
}

fn map_binop(op: &syn::BinOp, span: Span) -> Result<(BinOp, bool), FrontendError> {
    let mapped = match op {
        syn::BinOp::Add(_) => (BinOp::Add, false),
        syn::BinOp::Sub(_) => (BinOp::Sub, false),
        syn::BinOp::Mul(_) => (BinOp::Mul, false),
        syn::BinOp::BitAnd(_) => (BinOp::And, false),
        syn::BinOp::BitOr(_) => (BinOp::Or, false),
        syn::BinOp::BitXor(_) => (BinOp::Xor, false),
        syn::BinOp::Shl(_) => (BinOp::Shl, false),
        syn::BinOp::Shr(_) => (BinOp::Shr, false),
        syn::BinOp::Lt(_) => (BinOp::Lt, true),
        syn::BinOp::Eq(_) => (BinOp::Eq, true),
        syn::BinOp::Div(_) => {
            return Err(FrontendError::at(
                span,
                "bolme operatoru bu dilimde desteklenmiyor",
            ));
        }
        syn::BinOp::Rem(_) => {
            return Err(FrontendError::at(
                span,
                "mod operatoru bu dilimde desteklenmiyor",
            ));
        }
        syn::BinOp::And(_) => {
            return Err(FrontendError::at(
                span,
                "mantiksal && bu dilimde desteklenmiyor",
            ));
        }
        syn::BinOp::Or(_) => {
            return Err(FrontendError::at(
                span,
                "mantiksal || bu dilimde desteklenmiyor",
            ));
        }
        syn::BinOp::Le(_) | syn::BinOp::Ne(_) | syn::BinOp::Ge(_) | syn::BinOp::Gt(_) => {
            return Err(FrontendError::at(
                span,
                "bu karsilastirma operatoru bu dilimde desteklenmiyor",
            ));
        }
        _ => {
            return Err(FrontendError::at(span, "desteklenmeyen ikili operator"));
        }
    };
    Ok(mapped)
}

fn is_assign_op(op: &syn::BinOp) -> bool {
    matches!(
        op,
        syn::BinOp::AddAssign(_)
            | syn::BinOp::SubAssign(_)
            | syn::BinOp::MulAssign(_)
            | syn::BinOp::DivAssign(_)
            | syn::BinOp::RemAssign(_)
            | syn::BinOp::BitXorAssign(_)
            | syn::BinOp::BitAndAssign(_)
            | syn::BinOp::BitOrAssign(_)
            | syn::BinOp::ShlAssign(_)
            | syn::BinOp::ShrAssign(_)
    )
}

fn lower_unary(unary: &syn::ExprUnary, expected: Option<Ty>) -> Result<Expr, FrontendError> {
    match &unary.op {
        UnOp::Neg(_) => match &*unary.expr {
            SynExpr::Lit(lit) => match &lit.lit {
                Lit::Int(int) => {
                    let (value, ty) = lower_int_lit(int, expected)?;
                    Ok(Expr::Int(-value, ty))
                }
                Lit::Float(float) => {
                    let (value, ty) = lower_float_lit(float, expected)?;
                    Ok(Expr::Float(-value, ty))
                }
                _ => Err(FrontendError::at(
                    unary.span(),
                    "negatif islem yalnizca sayi literalinde destekleniyor",
                )),
            },
            _ => Err(FrontendError::at(
                unary.span(),
                "negatif islem yalnizca sayi literalinde destekleniyor",
            )),
        },
        UnOp::Not(_) => Err(FrontendError::at(
            unary.span(),
            "mantiksal degil (!) bu dilimde desteklenmiyor",
        )),
        UnOp::Deref(_) => Err(FrontendError::at(
            unary.span(),
            "dereference bu dilimde desteklenmiyor",
        )),
        _ => Err(FrontendError::at(
            unary.span(),
            "desteklenmeyen tekli operator",
        )),
    }
}

fn lower_call(call: &syn::ExprCall, ctx: &LowerCtx) -> Result<Expr, FrontendError> {
    let SynExpr::Path(path) = &*call.func else {
        return Err(FrontendError::at(
            call.func.span(),
            "cagri hedefi basit bir fonksiyon ismi olmali",
        ));
    };
    let name = path_ident(path)?;
    let expected_params = ctx
        .sigs
        .get(&name)
        .filter(|(params, _)| params.len() == call.args.len())
        .map(|(params, _)| params);

    let mut args = Vec::with_capacity(call.args.len());
    for (index, arg) in call.args.iter().enumerate() {
        let expected = expected_params
            .and_then(|params| params.get(index))
            .copied();
        args.push(lower_expr(arg, ctx, expected)?);
    }
    Ok(Expr::call(&name, args))
}

fn lower_method_call(method: &syn::ExprMethodCall, ctx: &LowerCtx) -> Result<Expr, FrontendError> {
    if method.turbofish.is_some() {
        return Err(FrontendError::at(
            method.turbofish.span(),
            "turbofish desteklenmiyor",
        ));
    }
    if method.method != "len" {
        return Err(FrontendError::at(
            method.method.span(),
            format!("metot desteklenmiyor: {}", method.method),
        ));
    }
    if !method.args.is_empty() {
        return Err(FrontendError::at(method.args.span(), "len() arguman almaz"));
    }
    let receiver = lower_expr(&method.receiver, ctx, None)?;
    Ok(Expr::len(receiver))
}

fn lower_struct_lit(
    struct_expr: &syn::ExprStruct,
    ctx: &LowerCtx,
    expected: Option<Ty>,
) -> Result<Expr, FrontendError> {
    if struct_expr.qself.is_some() {
        return Err(FrontendError::at(
            struct_expr.span(),
            "qualified struct yolu desteklenmiyor",
        ));
    }
    let Some(ident) = struct_expr.path.get_ident() else {
        return Err(FrontendError::at(
            struct_expr.span(),
            "struct ismi basit olmali",
        ));
    };
    let name = ident.to_string();
    let Some(id) = ctx.struct_ids.get(&name).copied() else {
        return Err(FrontendError::at(
            ident.span(),
            format!("tanimsiz struct: {name}"),
        ));
    };
    if let Some(Ty::Struct(expected_id)) = expected {
        if expected_id != id {
            return Err(FrontendError::at(
                struct_expr.span(),
                "struct literal beklenen struct tipiyle uyusmuyor",
            ));
        }
    }
    if struct_expr.dot2_token.is_some() || struct_expr.rest.is_some() {
        return Err(FrontendError::at(
            struct_expr.span(),
            "struct guncelleme sozdizimi (..) desteklenmiyor",
        ));
    }

    let def = &ctx.structs[id as usize];
    let mut provided: HashMap<String, Expr> = HashMap::new();
    for field in &struct_expr.fields {
        let Member::Named(field_ident) = &field.member else {
            return Err(FrontendError::at(
                field.member.span(),
                "yalnizca isimli struct alanlari destekleniyor",
            ));
        };
        let field_name = field_ident.to_string();
        let Some((_, field_ty)) = def.field(&field_name) else {
            return Err(FrontendError::at(
                field_ident.span(),
                format!("bilinmeyen struct alani: {field_name}"),
            ));
        };
        let value = lower_expr(&field.expr, ctx, Some(field_ty))?;
        if provided.insert(field_name.clone(), value).is_some() {
            return Err(FrontendError::at(
                field_ident.span(),
                format!("struct alani iki kez verilmis: {field_name}"),
            ));
        }
    }

    let mut values = Vec::with_capacity(def.fields.len());
    for (field_name, _) in &def.fields {
        let Some(value) = provided.remove(field_name.as_str()) else {
            return Err(FrontendError::at(
                struct_expr.span(),
                format!("eksik struct alani: {field_name}"),
            ));
        };
        values.push(value);
    }
    Ok(Expr::new_struct(id, values))
}

fn pattern_binding(pat: &Pat) -> Result<(String, bool, Option<&Type>), FrontendError> {
    match pat {
        Pat::Ident(ident) => {
            if ident.by_ref.is_some() || ident.subpat.is_some() {
                return Err(FrontendError::at(
                    pat.span(),
                    "ref/@ pattern'leri desteklenmiyor",
                ));
            }
            Ok((ident.ident.to_string(), ident.mutability.is_some(), None))
        }
        Pat::Type(typed) => {
            let (name, mutable, annotation) = pattern_binding(&typed.pat)?;
            if annotation.is_some() {
                return Err(FrontendError::at(
                    pat.span(),
                    "ic ice tip anotasyonu desteklenmiyor",
                ));
            }
            Ok((name, mutable, Some(typed.ty.as_ref())))
        }
        _ => Err(FrontendError::at(
            pat.span(),
            "yalnizca basit isim pattern'i destekleniyor",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emit::emit_module;

    #[test]
    fn demo_matches_hand_built_ir() {
        let source = include_str!("../docs/examples/demo.rs");
        let module = parse_module(source).expect("demo parse edilmeli");
        let expected = crate::demo::demo_module();
        assert_eq!(
            emit_module(&module).expect("frontend ciktisi derlenmeli"),
            emit_module(&expected).expect("elle IR derlenmeli")
        );
    }

    #[test]
    fn rejects_if() {
        let error = parse_module("pub fn f(x: i32) -> i32 { if x < 1 { return 0; } x }")
            .expect_err("if reddedilmeli");
        assert!(error.message.contains("if/else"), "{error}");
    }

    #[test]
    fn let_annotation_overflow_is_reported_by_emitter() {
        let module =
            parse_module("pub fn f() -> u8 { let x: u8 = 300; x }").expect("on yuz kabul etmeli");
        assert!(emit_module(&module).is_err());
    }

    #[test]
    fn negative_literal_is_lowered() {
        let module = parse_module("pub fn f() -> i32 { -5 }").expect("parse edilmeli");
        let js = emit_module(&module).expect("derlenmeli");
        assert!(js.contains("return (-5);"), "{js}");
    }

    #[test]
    fn struct_literal_reorders_fields() {
        let source = "struct P { x: i32, y: i32 } pub fn f() -> P { P { y: 1, x: 2 } }";
        let module = parse_module(source).expect("parse edilmeli");
        let js = emit_module(&module).expect("derlenmeli");
        assert!(js.contains("return { x: 2, y: 1 };"), "{js}");
    }

    #[test]
    fn unknown_comet_attribute_is_error() {
        let error = parse_module("#[comet::bogus] pub fn f() -> i32 { 0 }")
            .expect_err("bilinmeyen attribute reddedilmeli");
        assert!(
            error.message.contains("bilinmeyen comet attribute"),
            "{error}"
        );
    }

    #[test]
    fn unproven_narrowing_is_rejected() {
        let module = parse_module("pub fn f(x: i32) -> u8 { x as u8 }").expect("parse edilmeli");
        assert!(emit_module(&module).is_err());
    }
}
