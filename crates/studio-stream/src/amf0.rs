//! AMF0, the value encoding RTMP commands use.

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    Bool(bool),
    String(String),
    Object(Vec<(String, Value)>),
    /// An associative array (used for onMetaData).
    EcmaArray(Vec<(String, Value)>),
    Array(Vec<Value>),
    Null,
    Undefined,
}

impl Value {
    pub fn str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(p) | Value::EcmaArray(p) => p.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
}

pub fn obj(props: &[(&str, Value)]) -> Value {
    Value::Object(props.iter().map(|(k, v)| (k.to_string(), v.clone())).collect())
}

fn put_str16(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u16).to_be_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn put_props(out: &mut Vec<u8>, props: &[(String, Value)]) {
    for (k, v) in props {
        put_str16(out, k);
        put(out, v);
    }
    out.extend_from_slice(&[0, 0, 9]);
}

fn put(out: &mut Vec<u8>, v: &Value) {
    match v {
        Value::Number(n) => {
            out.push(0x00);
            out.extend_from_slice(&n.to_be_bytes());
        }
        Value::Bool(b) => out.extend_from_slice(&[0x01, *b as u8]),
        Value::String(s) if s.len() > 0xffff => {
            out.push(0x0c);
            out.extend_from_slice(&(s.len() as u32).to_be_bytes());
            out.extend_from_slice(s.as_bytes());
        }
        Value::String(s) => {
            out.push(0x02);
            put_str16(out, s);
        }
        Value::Object(p) => {
            out.push(0x03);
            put_props(out, p);
        }
        Value::EcmaArray(p) => {
            out.push(0x08);
            out.extend_from_slice(&(p.len() as u32).to_be_bytes());
            put_props(out, p);
        }
        Value::Array(a) => {
            out.push(0x0a);
            out.extend_from_slice(&(a.len() as u32).to_be_bytes());
            for x in a {
                put(out, x);
            }
        }
        Value::Null => out.push(0x05),
        Value::Undefined => out.push(0x06),
    }
}

pub fn encode(values: &[Value]) -> Vec<u8> {
    let mut out = Vec::new();
    for v in values {
        put(&mut out, v);
    }
    out
}

struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        if self.pos + n > self.b.len() {
            return Err("AMF0 value runs past the end".into());
        }
        let s = &self.b[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    fn u16(&mut self) -> Result<usize, String> {
        let s = self.take(2)?;
        Ok(u16::from_be_bytes([s[0], s[1]]) as usize)
    }
    fn u32(&mut self) -> Result<usize, String> {
        let s = self.take(4)?;
        Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as usize)
    }
    fn str16(&mut self) -> Result<String, String> {
        let n = self.u16()?;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    fn props(&mut self) -> Result<Vec<(String, Value)>, String> {
        let mut out = Vec::new();
        while self.pos < self.b.len() {
            if self.b[self.pos..].starts_with(&[0, 0, 9]) {
                self.pos += 3;
                break;
            }
            let k = self.str16()?;
            let v = self.value()?;
            out.push((k, v));
        }
        Ok(out)
    }
    fn value(&mut self) -> Result<Value, String> {
        let t = self.take(1)?[0];
        Ok(match t {
            0x00 => {
                let s = self.take(8)?;
                Value::Number(f64::from_be_bytes(s.try_into().unwrap()))
            }
            0x01 => Value::Bool(self.take(1)?[0] != 0),
            0x02 => Value::String(self.str16()?),
            0x03 => Value::Object(self.props()?),
            0x05 => Value::Null,
            0x06 => Value::Undefined,
            0x08 => {
                self.take(4)?;
                Value::EcmaArray(self.props()?)
            }
            0x0a => {
                let n = self.u32()?;
                let mut a = Vec::new();
                for _ in 0..n {
                    a.push(self.value()?);
                }
                Value::Array(a)
            }
            0x0b => {
                let s = self.take(10)?;
                Value::Number(f64::from_be_bytes(s[..8].try_into().unwrap()))
            }
            0x0c => {
                let n = self.u32()?;
                Value::String(String::from_utf8_lossy(self.take(n)?).into_owned())
            }
            other => return Err(format!("unsupported AMF0 type {other:#x}")),
        })
    }
}

pub fn decode(b: &[u8]) -> Result<Vec<Value>, String> {
    let mut r = Reader { b, pos: 0 };
    let mut out = Vec::new();
    while r.pos < b.len() {
        out.push(r.value()?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let vals = vec![
            Value::String("connect".into()),
            Value::Number(1.0),
            obj(&[("app", Value::String("live".into())), ("tcUrl", Value::String("rtmp://x/live".into()))]),
            Value::Null,
            Value::Bool(true),
            Value::EcmaArray(vec![("width".into(), Value::Number(1920.0))]),
            Value::Array(vec![Value::Undefined]),
        ];
        let b = encode(&vals);
        let back = decode(&b).unwrap();
        assert_eq!(back, vals);
        assert_eq!(back[2].get("app").and_then(Value::str), Some("live"));
        assert!(decode(&[0x02, 0x00, 0x05, b'a']).is_err());
    }
}
