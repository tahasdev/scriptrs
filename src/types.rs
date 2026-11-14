//! Skaler tipler ve bunların JS'teki daraltma (narrowing) kalıpları.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ty {
    I8,
    I16,
    I32,
    U8,
    U16,
    U32,
    F32,
    F64,
    Bool,
    /// `Uint8Array`. Eleman tipi u8, uzunluk i32 aralığında kabul edilir.
    U8Arr,
    /// Nominal, sabit düzenli struct. Kimlik `Module::structs` içine indekstir.
    Struct(u32),
    /// Sabit düzenli struct dizisi (düz JS `Array`). Elemanlar aynı hidden class'ta olmalı.
    StructArr(u32),
}

impl Ty {
    pub fn name(self) -> &'static str {
        match self {
            Ty::I8 => "i8",
            Ty::I16 => "i16",
            Ty::I32 => "i32",
            Ty::U8 => "u8",
            Ty::U16 => "u16",
            Ty::U32 => "u32",
            Ty::F32 => "f32",
            Ty::F64 => "f64",
            Ty::Bool => "bool",
            Ty::U8Arr => "u8[]",
            Ty::Struct(_) => "struct",
            Ty::StructArr(_) => "struct[]",
        }
    }

    pub fn is_array(self) -> bool {
        matches!(self, Ty::U8Arr | Ty::StructArr(_))
    }

    pub fn struct_id(self) -> Option<u32> {
        match self {
            Ty::Struct(id) => Some(id),
            _ => None,
        }
    }

    pub fn struct_arr_id(self) -> Option<u32> {
        match self {
            Ty::StructArr(id) => Some(id),
            _ => None,
        }
    }

    pub fn is_int(self) -> bool {
        matches!(
            self,
            Ty::I8 | Ty::I16 | Ty::I32 | Ty::U8 | Ty::U16 | Ty::U32
        )
    }

    pub fn is_float(self) -> bool {
        matches!(self, Ty::F32 | Ty::F64)
    }

    /// Tam sayı tiplerinin (alt, üst) sınırları.
    pub fn int_bounds(self) -> Option<(i128, i128)> {
        match self {
            Ty::I8 => Some((-128, 127)),
            Ty::I16 => Some((-32_768, 32_767)),
            Ty::I32 => Some((-2_147_483_648, 2_147_483_647)),
            Ty::U8 => Some((0, 255)),
            Ty::U16 => Some((0, 65_535)),
            Ty::U32 => Some((0, 4_294_967_295)),
            _ => None,
        }
    }

    /// Değeri bu tipe sarar (wrapping semantiği). Kod ifadesi döner.
    ///
    /// NOT (v0): u32 şimdilik `>>> 0` ile işaretsiz double olarak tutulur.
    /// Sıcak yolda bit-deseni (int32) temsiline geçmek bir sonraki adım.
    pub fn narrow(self, code: &str) -> String {
        match self {
            Ty::I8 => format!("({code} << 24 >> 24)"),
            Ty::I16 => format!("({code} << 16 >> 16)"),
            Ty::I32 => format!("({code} | 0)"),
            Ty::U8 => format!("({code} & 255)"),
            Ty::U16 => format!("({code} & 65535)"),
            Ty::U32 => format!("({code} >>> 0)"),
            Ty::F32 => format!("Math.fround({code})"),
            Ty::F64 | Ty::Bool => code.to_string(),
            // Dizi/struct değerleri daraltılmaz; bu kola yalnızca yanlış kullanımda düşülür.
            Ty::U8Arr | Ty::Struct(_) | Ty::StructArr(_) => code.to_string(),
        }
    }
}
