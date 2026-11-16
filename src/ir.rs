//! Tipli ara dil (IR). Sınır politikası (Policy) sözdiziminde geliştiricinin elindedir.

use crate::types::Ty;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    And,
    Or,
    Xor,
    Shl,
    Shr,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    LogicalAnd,
    LogicalOr,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Int(i128, Ty),
    Float(f64, Ty),
    Bool(bool),
    Var(String),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    /// Mantıksal değil. Operand `bool` olmalıdır.
    Not(Box<Expr>),
    /// Modül içi (dışa aktarılmamış) fonksiyon çağrısı. Guard çalışmaz,
    /// Refine edilmiş parametreler için argüman aralığı derleme zamanında kanıtlanmalıdır.
    Call(String, Vec<Expr>),
    /// `new Uint8Array(len)`. `len` negatif olamaz; aralık kanıtı gerekir.
    NewArr(Ty, Box<Expr>),
    /// Dizinin uzunluğu. Sonuç `u32` ve `[0, u32::MAX]` aralığındadır.
    Len(Box<Expr>),
    /// Dizi elemanı okuma. İndeksin sınır içinde olduğu kanıtlanmalıdır.
    Index(Box<Expr>, Box<Expr>),
    /// Sabit düzenli struct oluşturma. Alan sırası `StructDef` ile aynıdır.
    NewStruct(u32, Vec<Expr>),
    /// Struct alanı okuma.
    Field(Box<Expr>, String),
    /// Aralık kanıtına dayalı tip dönüşümü. Genişletme bedavadır; daraltma
    /// yalnızca kaynak aralığı hedef tipe sığıyorsa kabul edilir.
    Cast(Box<Expr>, Ty),
}

impl Expr {
    pub fn var(name: &str) -> Expr {
        Expr::Var(name.to_string())
    }
    pub fn int(v: i128, ty: Ty) -> Expr {
        Expr::Int(v, ty)
    }
    pub fn bool(v: bool) -> Expr {
        Expr::Bool(v)
    }
    pub fn bin(op: BinOp, a: Expr, b: Expr) -> Expr {
        Expr::Bin(op, Box::new(a), Box::new(b))
    }
    pub fn logical_not(e: Expr) -> Expr {
        Expr::Not(Box::new(e))
    }
    pub fn call(name: &str, args: Vec<Expr>) -> Expr {
        Expr::Call(name.to_string(), args)
    }
    pub fn new_u8_arr(len: Expr) -> Expr {
        Expr::NewArr(Ty::U8Arr, Box::new(len))
    }
    pub fn len(arr: Expr) -> Expr {
        Expr::Len(Box::new(arr))
    }
    pub fn index(arr: Expr, idx: Expr) -> Expr {
        Expr::Index(Box::new(arr), Box::new(idx))
    }
    pub fn new_struct(id: u32, fields: Vec<Expr>) -> Expr {
        Expr::NewStruct(id, fields)
    }
    pub fn field(obj: Expr, name: &str) -> Expr {
        Expr::Field(Box::new(obj), name.to_string())
    }
    pub fn cast(e: Expr, ty: Ty) -> Expr {
        Expr::Cast(Box::new(e), ty)
    }
}

/// Dışarıdan (JS tarafından) gelen değer için sınır politikası.
/// Yalnızca dışa aktarılan (exported) fonksiyonlarda guard üretir.
/// İç fonksiyonlarda yalnızca `Refine` anlamlıdır (çağıran kanıtlamak zorundadır).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Policy {
    /// Tipe uymuyorsa hata fırlatır (varsayılan).
    Strict,
    /// Değeri sarar (`|0`, `& 255` ...), hata yok.
    Wrap,
    /// Guard yok. Geliştirici sorumluluğu (Rust'taki `unsafe` gibi).
    Trusted,
    /// Strict + aralık kontrolü. İçeride bu aralık analize girer.
    Refine(i128, i128),
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub ty: Ty,
    pub policy: Policy,
}

impl Param {
    pub fn new(name: &str, ty: Ty, policy: Policy) -> Param {
        Param {
            name: name.to_string(),
            ty,
            policy,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Stmt {
    /// Değişmez yerel değişken. Aralığı ifadeden gelir.
    Let(String, Expr),
    /// Değişebilir yerel değişken. Aralığı (muhafazakâr) tipin tüm aralığıdır.
    Var(String, Expr),
    /// Değişebilir değişkene atama.
    Assign(String, Expr),
    /// Dizi elemanına yazma. İndeks kanıtı `Index` ile aynıdır.
    IndexSet(Box<Expr>, Expr, Expr),
    /// `for (var = start; var < end; var++)`. `end` döngü başında bir kez hesaplanır,
    /// bu yüzden `var` aralığı `[start.lo, end.hi - 1]` olarak kanıtlanır ve `var++` taşmaz.
    For {
        var: String,
        start: Expr,
        end: Expr,
        body: Vec<Stmt>,
    },
    /// Koşullu blok. `else` boşsa yalnızca `then` üretilir.
    If {
        cond: Expr,
        then: Vec<Stmt>,
        else_: Vec<Stmt>,
    },
    /// Koşul her turda yeniden hesaplanır.
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    /// Yalnızca bir döngü gövdesinde geçerlidir.
    Break,
    /// Yalnızca bir döngü gövdesinde geçerlidir.
    Continue,
    Return(Expr),
}

impl Stmt {
    pub fn index_set(arr: Expr, idx: Expr, value: Expr) -> Stmt {
        Stmt::IndexSet(Box::new(arr), idx, value)
    }

    pub fn if_(cond: Expr, then: Vec<Stmt>, else_: Vec<Stmt>) -> Stmt {
        Stmt::If { cond, then, else_ }
    }

    pub fn while_(cond: Expr, body: Vec<Stmt>) -> Stmt {
        Stmt::While { cond, body }
    }
}

#[derive(Debug, Clone)]
pub struct Func {
    pub name: String,
    pub params: Vec<Param>,
    pub ret: Ty,
    pub body: Vec<Stmt>,
    /// true: JS'e `export` edilir ve parametre guard'ları üretilir.
    /// false: iç fonksiyon, guard yok, yalnızca modül içinden çağrılabilir.
    pub exported: bool,
}

impl Func {
    pub fn new_export(name: &str, params: Vec<Param>, ret: Ty, body: Vec<Stmt>) -> Func {
        Func {
            name: name.to_string(),
            params,
            ret,
            body,
            exported: true,
        }
    }

    pub fn new_internal(name: &str, params: Vec<Param>, ret: Ty, body: Vec<Stmt>) -> Func {
        Func {
            name: name.to_string(),
            params,
            ret,
            body,
            exported: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct StructDef {
    pub name: String,
    /// Alan sırası hidden class'ı belirler; oluşturma ve erişim bu sırayı korur.
    pub fields: Vec<(String, Ty)>,
}

impl StructDef {
    pub fn new(name: &str, fields: &[(&str, Ty)]) -> StructDef {
        StructDef {
            name: name.to_string(),
            fields: fields.iter().map(|(n, t)| (n.to_string(), *t)).collect(),
        }
    }

    pub fn field(&self, name: &str) -> Option<(usize, Ty)> {
        self.fields
            .iter()
            .position(|(n, _)| n == name)
            .map(|i| (i, self.fields[i].1))
    }
}

#[derive(Debug, Clone, Default)]
pub struct Module {
    pub funcs: Vec<Func>,
    pub structs: Vec<StructDef>,
}
