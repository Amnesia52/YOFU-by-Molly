use super::session::ValueType;

/// Exact и т.п. — держим больше, иначе реальное значение часто не попадает в список.
pub const MAX_HITS: usize = 1_000_000;
pub const MAX_HITS_UNKNOWN: usize = 120_000;
pub const UI_HIT_LIMIT: usize = 2_000;
/// Читаем небольшими страницами и отдаём CPU (как CE worker + Sleep).
pub const SCAN_CHUNK: usize = 256 * 1024;
pub const YIELD_EVERY_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy)]
pub struct Hit {
    pub addr: u64,
    pub prev: f64,
}

pub fn type_size(ty: ValueType) -> usize {
    match ty {
        ValueType::Byte => 1,
        ValueType::Int16 => 2,
        ValueType::Int | ValueType::Float => 4,
        ValueType::Int64 | ValueType::Double => 8,
    }
}

pub fn encode_value(v: f64, ty: ValueType) -> Vec<u8> {
    match ty {
        ValueType::Byte => vec![(v.round() as i64).clamp(0, 255) as u8],
        ValueType::Int16 => (v.round() as i16).to_le_bytes().to_vec(),
        ValueType::Int => (v.round() as i32).to_le_bytes().to_vec(),
        ValueType::Int64 => (v.round() as i64).to_le_bytes().to_vec(),
        ValueType::Float => (v as f32).to_le_bytes().to_vec(),
        ValueType::Double => v.to_le_bytes().to_vec(),
    }
}

pub fn decode_value(buf: &[u8], ty: ValueType) -> Option<f64> {
    let n = type_size(ty);
    if buf.len() < n {
        return None;
    }
    Some(match ty {
        ValueType::Byte => buf[0] as f64,
        ValueType::Int16 => i16::from_le_bytes([buf[0], buf[1]]) as f64,
        ValueType::Int => i32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]) as f64,
        ValueType::Int64 => {
            i64::from_le_bytes([
                buf[0], buf[1], buf[2], buf[3], buf[4], buf[5], buf[6], buf[7],
            ]) as f64
        }
        ValueType::Float => f32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]) as f64,
        ValueType::Double => f64::from_le_bytes([
            buf[0], buf[1], buf[2], buf[3], buf[4], buf[5], buf[6], buf[7],
        ]),
    })
}

pub fn values_equal(a: f64, b: f64, ty: ValueType) -> bool {
    match ty {
        ValueType::Float | ValueType::Double => (a - b).abs() < 0.0001,
        _ => a.round() as i64 == b.round() as i64,
    }
}

fn push_hit(out: &mut Vec<Hit>, addr: u64, prev: f64, cap: usize) -> bool {
    out.push(Hit { addr, prev });
    out.len() < cap
}

pub fn scan_compare(
    base: u64,
    data: &[u8],
    ty: ValueType,
    mode: &str,
    value: Option<f64>,
    value2: Option<f64>,
    out: &mut Vec<Hit>,
    cap: usize,
) -> Result<bool, String> {
    let step = type_size(ty);
    if data.len() < step {
        return Ok(true);
    }
    let last = data.len() - step;
    let mut i = 0usize;
    while i <= last {
        let Some(cur) = decode_value(&data[i..], ty) else {
            i += step;
            continue;
        };
        let ok = match mode {
            "exact" => {
                let v = value.ok_or("Нужно значение")?;
                values_equal(cur, v, ty)
            }
            "bigger" => {
                let v = value.ok_or("Нужно значение")?;
                cur > v
            }
            "smaller" => {
                let v = value.ok_or("Нужно значение")?;
                cur < v
            }
            "between" => {
                let a = value.ok_or("Нужно значение от")?;
                let b = value2.ok_or("Нужно значение до")?;
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                cur >= lo && cur <= hi
            }
            "unknown" => true,
            other => return Err(format!("Неизвестный режим первого скана: {other}")),
        };
        if ok && !push_hit(out, base + i as u64, cur, cap) {
            return Ok(false);
        }
        i += step;
    }
    Ok(true)
}

pub fn fmt_addr(addr: u64) -> String {
    format!("0x{addr:X}")
}

pub fn parse_addr(s: &str) -> Result<u64, String> {
    let t = s.trim().trim_start_matches("0x").trim_start_matches("0X");
    u64::from_str_radix(t, 16).map_err(|_| format!("Некорректный адрес: {s}"))
}
