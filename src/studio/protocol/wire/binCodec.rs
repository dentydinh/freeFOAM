use serde::de::{
    self, DeserializeOwned, EnumAccess, MapAccess, SeqAccess, VariantAccess, Visitor,
};
use serde::ser::{
    self, Serialize, SerializeMap, SerializeSeq, SerializeStruct, SerializeStructVariant,
    SerializeTuple, SerializeTupleStruct, SerializeTupleVariant,
};
use std::fmt;

const TAG_BOOL: u8 = 1;
const TAG_I8: u8 = 2;
const TAG_I16: u8 = 3;
const TAG_I32: u8 = 4;
const TAG_I64: u8 = 5;
const TAG_I128: u8 = 6;
const TAG_U8: u8 = 7;
const TAG_U16: u8 = 8;
const TAG_U32: u8 = 9;
const TAG_U64: u8 = 10;
const TAG_U128: u8 = 11;
const TAG_F32: u8 = 12;
const TAG_F64: u8 = 13;
const TAG_CHAR: u8 = 14;
const TAG_STR: u8 = 15;
const TAG_BYTES: u8 = 16;
const TAG_NONE: u8 = 17;
const TAG_SOME: u8 = 18;
const TAG_UNIT: u8 = 19;
const TAG_SEQ: u8 = 20;
const TAG_MAP: u8 = 21;
const TAG_ENUM_UNIT: u8 = 22;
const TAG_ENUM_NEWTYPE: u8 = 23;
const TAG_ENUM_TUPLE: u8 = 24;
const TAG_ENUM_STRUCT: u8 = 25;

#[derive(Debug, Clone)]
pub struct BinCodecError(pub String);

impl fmt::Display for BinCodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for BinCodecError {}

impl ser::Error for BinCodecError {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Self(msg.to_string())
    }
}

impl de::Error for BinCodecError {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Self(msg.to_string())
    }
}

pub fn toBytes<T: Serialize>(value: &T) -> Result<Vec<u8>, BinCodecError> {
    let mut ser = BinSerializer { out: Vec::with_capacity(256) };
    value.serialize(&mut ser)?;
    Ok(ser.out)
}

pub fn fromBytes<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, BinCodecError> {
    let mut de = BinDeserializer { input: bytes, pos: 0 };
    T::deserialize(&mut de)
}

struct BinSerializer {
    out: Vec<u8>,
}

impl BinSerializer {
    fn writeU32(&mut self, v: u32) {
        self.out.extend_from_slice(&v.to_le_bytes());
    }

    fn writeRawStr(&mut self, s: &str) {
        self.writeU32(s.len() as u32);
        self.out.extend_from_slice(s.as_bytes());
    }

    fn reserveLen(&mut self) -> usize {
        let pos = self.out.len();
        self.out.extend_from_slice(&0u32.to_le_bytes());
        pos
    }

    fn patchLen(&mut self, pos: usize, count: u32) {
        self.out[pos..pos + 4].copy_from_slice(&count.to_le_bytes());
    }
}

struct CountedCompound<'a> {
    ser: &'a mut BinSerializer,
    lenPos: usize,
    count: u32,
}

impl<'a> CountedCompound<'a> {
    fn finish(self) -> Result<(), BinCodecError> {
        self.ser.patchLen(self.lenPos, self.count);
        Ok(())
    }
}

impl<'a> SerializeSeq for CountedCompound<'a> {
    type Ok = ();
    type Error = BinCodecError;

    fn serialize_element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), BinCodecError> {
        self.count += 1;
        value.serialize(&mut *self.ser)
    }

    fn end(self) -> Result<(), BinCodecError> {
        self.finish()
    }
}

impl<'a> SerializeTuple for CountedCompound<'a> {
    type Ok = ();
    type Error = BinCodecError;

    fn serialize_element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), BinCodecError> {
        self.count += 1;
        value.serialize(&mut *self.ser)
    }

    fn end(self) -> Result<(), BinCodecError> {
        self.finish()
    }
}

impl<'a> SerializeTupleStruct for CountedCompound<'a> {
    type Ok = ();
    type Error = BinCodecError;

    fn serialize_field<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), BinCodecError> {
        self.count += 1;
        value.serialize(&mut *self.ser)
    }

    fn end(self) -> Result<(), BinCodecError> {
        self.finish()
    }
}

impl<'a> SerializeTupleVariant for CountedCompound<'a> {
    type Ok = ();
    type Error = BinCodecError;

    fn serialize_field<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), BinCodecError> {
        self.count += 1;
        value.serialize(&mut *self.ser)
    }

    fn end(self) -> Result<(), BinCodecError> {
        self.finish()
    }
}

impl<'a> SerializeMap for CountedCompound<'a> {
    type Ok = ();
    type Error = BinCodecError;

    fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), BinCodecError> {
        self.count += 1;
        key.serialize(&mut *self.ser)
    }

    fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), BinCodecError> {
        value.serialize(&mut *self.ser)
    }

    fn end(self) -> Result<(), BinCodecError> {
        self.finish()
    }
}

impl<'a> SerializeStruct for CountedCompound<'a> {
    type Ok = ();
    type Error = BinCodecError;

    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), BinCodecError> {
        self.count += 1;
        self.ser.out.push(TAG_STR);
        self.ser.writeRawStr(key);
        value.serialize(&mut *self.ser)
    }

    fn end(self) -> Result<(), BinCodecError> {
        self.finish()
    }
}

impl<'a> SerializeStructVariant for CountedCompound<'a> {
    type Ok = ();
    type Error = BinCodecError;

    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), BinCodecError> {
        self.count += 1;
        self.ser.out.push(TAG_STR);
        self.ser.writeRawStr(key);
        value.serialize(&mut *self.ser)
    }

    fn end(self) -> Result<(), BinCodecError> {
        self.finish()
    }
}

impl<'a> ser::Serializer for &'a mut BinSerializer {
    type Ok = ();
    type Error = BinCodecError;
    type SerializeSeq = CountedCompound<'a>;
    type SerializeTuple = CountedCompound<'a>;
    type SerializeTupleStruct = CountedCompound<'a>;
    type SerializeTupleVariant = CountedCompound<'a>;
    type SerializeMap = CountedCompound<'a>;
    type SerializeStruct = CountedCompound<'a>;
    type SerializeStructVariant = CountedCompound<'a>;

    fn serialize_bool(self, v: bool) -> Result<(), BinCodecError> {
        self.out.push(TAG_BOOL);
        self.out.push(u8::from(v));
        Ok(())
    }

    fn serialize_i8(self, v: i8) -> Result<(), BinCodecError> {
        self.out.push(TAG_I8);
        self.out.push(v as u8);
        Ok(())
    }

    fn serialize_i16(self, v: i16) -> Result<(), BinCodecError> {
        self.out.push(TAG_I16);
        self.out.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_i32(self, v: i32) -> Result<(), BinCodecError> {
        self.out.push(TAG_I32);
        self.out.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_i64(self, v: i64) -> Result<(), BinCodecError> {
        self.out.push(TAG_I64);
        self.out.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_i128(self, v: i128) -> Result<(), BinCodecError> {
        self.out.push(TAG_I128);
        self.out.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_u8(self, v: u8) -> Result<(), BinCodecError> {
        self.out.push(TAG_U8);
        self.out.push(v);
        Ok(())
    }

    fn serialize_u16(self, v: u16) -> Result<(), BinCodecError> {
        self.out.push(TAG_U16);
        self.out.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_u32(self, v: u32) -> Result<(), BinCodecError> {
        self.out.push(TAG_U32);
        self.out.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_u64(self, v: u64) -> Result<(), BinCodecError> {
        self.out.push(TAG_U64);
        self.out.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_u128(self, v: u128) -> Result<(), BinCodecError> {
        self.out.push(TAG_U128);
        self.out.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_f32(self, v: f32) -> Result<(), BinCodecError> {
        self.out.push(TAG_F32);
        self.out.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_f64(self, v: f64) -> Result<(), BinCodecError> {
        self.out.push(TAG_F64);
        self.out.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_char(self, v: char) -> Result<(), BinCodecError> {
        self.out.push(TAG_CHAR);
        self.writeU32(v as u32);
        Ok(())
    }

    fn serialize_str(self, v: &str) -> Result<(), BinCodecError> {
        self.out.push(TAG_STR);
        self.writeRawStr(v);
        Ok(())
    }

    fn serialize_bytes(self, v: &[u8]) -> Result<(), BinCodecError> {
        self.out.push(TAG_BYTES);
        self.writeU32(v.len() as u32);
        self.out.extend_from_slice(v);
        Ok(())
    }

    fn serialize_none(self) -> Result<(), BinCodecError> {
        self.out.push(TAG_NONE);
        Ok(())
    }

    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<(), BinCodecError> {
        self.out.push(TAG_SOME);
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<(), BinCodecError> {
        self.out.push(TAG_UNIT);
        Ok(())
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<(), BinCodecError> {
        self.serialize_unit()
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _variantIndex: u32,
        variant: &'static str,
    ) -> Result<(), BinCodecError> {
        self.out.push(TAG_ENUM_UNIT);
        self.writeRawStr(variant);
        Ok(())
    }

    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<(), BinCodecError> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        _variantIndex: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<(), BinCodecError> {
        self.out.push(TAG_ENUM_NEWTYPE);
        self.writeRawStr(variant);
        value.serialize(self)
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<CountedCompound<'a>, BinCodecError> {
        self.out.push(TAG_SEQ);
        let lenPos = self.reserveLen();
        Ok(CountedCompound { ser: self, lenPos, count: 0 })
    }

    fn serialize_tuple(self, _len: usize) -> Result<CountedCompound<'a>, BinCodecError> {
        self.serialize_seq(None)
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<CountedCompound<'a>, BinCodecError> {
        self.serialize_seq(None)
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _variantIndex: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<CountedCompound<'a>, BinCodecError> {
        self.out.push(TAG_ENUM_TUPLE);
        self.writeRawStr(variant);
        let lenPos = self.reserveLen();
        Ok(CountedCompound { ser: self, lenPos, count: 0 })
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<CountedCompound<'a>, BinCodecError> {
        self.out.push(TAG_MAP);
        let lenPos = self.reserveLen();
        Ok(CountedCompound { ser: self, lenPos, count: 0 })
    }

    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<CountedCompound<'a>, BinCodecError> {
        self.out.push(TAG_MAP);
        let lenPos = self.reserveLen();
        Ok(CountedCompound { ser: self, lenPos, count: 0 })
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _variantIndex: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<CountedCompound<'a>, BinCodecError> {
        self.out.push(TAG_ENUM_STRUCT);
        self.writeRawStr(variant);
        let lenPos = self.reserveLen();
        Ok(CountedCompound { ser: self, lenPos, count: 0 })
    }
}

struct BinDeserializer<'de> {
    input: &'de [u8],
    pos: usize,
}

impl<'de> BinDeserializer<'de> {
    fn take(&mut self, n: usize) -> Result<&'de [u8], BinCodecError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| BinCodecError("binary overflow".into()))?;
        if end > self.input.len() {
            return Err(BinCodecError("unexpected EOF in binary payload".into()));
        }
        let s = &self.input[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn readU8(&mut self) -> Result<u8, BinCodecError> {
        Ok(self.take(1)?[0])
    }

    fn readU16(&mut self) -> Result<u16, BinCodecError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }

    fn readU32(&mut self) -> Result<u32, BinCodecError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn readU64(&mut self) -> Result<u64, BinCodecError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    fn readU128(&mut self) -> Result<u128, BinCodecError> {
        Ok(u128::from_le_bytes(self.take(16)?.try_into().unwrap()))
    }

    fn readRawStr(&mut self) -> Result<&'de str, BinCodecError> {
        let len = self.readU32()? as usize;
        let bytes = self.take(len)?;
        std::str::from_utf8(bytes).map_err(|e| BinCodecError(format!("invalid utf-8: {e}")))
    }
}

struct SeqReader<'a, 'de> {
    de: &'a mut BinDeserializer<'de>,
    remaining: usize,
}

impl<'a, 'de> SeqAccess<'de> for SeqReader<'a, 'de> {
    type Error = BinCodecError;

    fn next_element_seed<T: de::DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, BinCodecError> {
        if self.remaining == 0 {
            return Ok(None);
        }
        self.remaining -= 1;
        seed.deserialize(&mut *self.de).map(Some)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.remaining)
    }
}

struct MapReader<'a, 'de> {
    de: &'a mut BinDeserializer<'de>,
    remaining: usize,
}

impl<'a, 'de> MapAccess<'de> for MapReader<'a, 'de> {
    type Error = BinCodecError;

    fn next_key_seed<K: de::DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, BinCodecError> {
        if self.remaining == 0 {
            return Ok(None);
        }
        self.remaining -= 1;
        seed.deserialize(&mut *self.de).map(Some)
    }

    fn next_value_seed<V: de::DeserializeSeed<'de>>(
        &mut self,
        seed: V,
    ) -> Result<V::Value, BinCodecError> {
        seed.deserialize(&mut *self.de)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.remaining)
    }
}

struct StrIdentifier<'de>(&'de str);

impl<'de> de::Deserializer<'de> for StrIdentifier<'de> {
    type Error = BinCodecError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, BinCodecError> {
        visitor.visit_borrowed_str(self.0)
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple
        tuple_struct map struct enum identifier ignored_any
    }
}

struct EnumReader<'a, 'de> {
    de: &'a mut BinDeserializer<'de>,
    tag: u8,
    variant: &'de str,
}

impl<'a, 'de> EnumAccess<'de> for EnumReader<'a, 'de> {
    type Error = BinCodecError;
    type Variant = Self;

    fn variant_seed<V: de::DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> Result<(V::Value, Self::Variant), BinCodecError> {
        let val = seed.deserialize(StrIdentifier(self.variant))?;
        Ok((val, self))
    }
}

impl<'a, 'de> VariantAccess<'de> for EnumReader<'a, 'de> {
    type Error = BinCodecError;

    fn unit_variant(self) -> Result<(), BinCodecError> {
        if self.tag == TAG_ENUM_UNIT {
            Ok(())
        } else {
            Err(BinCodecError("expected unit enum variant".into()))
        }
    }

    fn newtype_variant_seed<T: de::DeserializeSeed<'de>>(
        self,
        seed: T,
    ) -> Result<T::Value, BinCodecError> {
        if self.tag != TAG_ENUM_NEWTYPE {
            return Err(BinCodecError("expected newtype enum variant".into()));
        }
        seed.deserialize(self.de)
    }

    fn tuple_variant<V: Visitor<'de>>(
        self,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, BinCodecError> {
        if self.tag != TAG_ENUM_TUPLE {
            return Err(BinCodecError("expected tuple enum variant".into()));
        }
        let count = self.de.readU32()? as usize;
        visitor.visit_seq(SeqReader { de: self.de, remaining: count })
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, BinCodecError> {
        if self.tag != TAG_ENUM_STRUCT {
            return Err(BinCodecError("expected struct enum variant".into()));
        }
        let count = self.de.readU32()? as usize;
        visitor.visit_map(MapReader { de: self.de, remaining: count })
    }
}

impl<'a, 'de> de::Deserializer<'de> for &'a mut BinDeserializer<'de> {
    type Error = BinCodecError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, BinCodecError> {
        let tag = self.readU8()?;
        match tag {
            TAG_BOOL => visitor.visit_bool(self.readU8()? != 0),
            TAG_I8 => visitor.visit_i8(self.readU8()? as i8),
            TAG_I16 => visitor.visit_i16(self.readU16()? as i16),
            TAG_I32 => visitor.visit_i32(self.readU32()? as i32),
            TAG_I64 => visitor.visit_i64(self.readU64()? as i64),
            TAG_I128 => visitor.visit_i128(self.readU128()? as i128),
            TAG_U8 => visitor.visit_u8(self.readU8()?),
            TAG_U16 => visitor.visit_u16(self.readU16()?),
            TAG_U32 => visitor.visit_u32(self.readU32()?),
            TAG_U64 => visitor.visit_u64(self.readU64()?),
            TAG_U128 => visitor.visit_u128(self.readU128()?),
            TAG_F32 => visitor.visit_f32(f32::from_bits(self.readU32()?)),
            TAG_F64 => visitor.visit_f64(f64::from_bits(self.readU64()?)),
            TAG_CHAR => {
                let cp = self.readU32()?;
                let c = char::from_u32(cp)
                    .ok_or_else(|| BinCodecError(format!("invalid char code {cp}")))?;
                visitor.visit_char(c)
            }
            TAG_STR => visitor.visit_borrowed_str(self.readRawStr()?),
            TAG_BYTES => {
                let len = self.readU32()? as usize;
                visitor.visit_borrowed_bytes(self.take(len)?)
            }
            TAG_NONE => visitor.visit_none(),
            TAG_SOME => visitor.visit_some(self),
            TAG_UNIT => visitor.visit_unit(),
            TAG_SEQ => {
                let len = self.readU32()? as usize;
                visitor.visit_seq(SeqReader { de: self, remaining: len })
            }
            TAG_MAP => {
                let len = self.readU32()? as usize;
                visitor.visit_map(MapReader { de: self, remaining: len })
            }
            TAG_ENUM_UNIT | TAG_ENUM_NEWTYPE | TAG_ENUM_TUPLE | TAG_ENUM_STRUCT => {
                let variant = self.readRawStr()?;
                visitor.visit_enum(EnumReader { de: self, tag, variant })
            }
            other => Err(BinCodecError(format!("unknown binary tag {other}"))),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, BinCodecError> {
        let tag = self.readU8()?;
        match tag {
            TAG_NONE => visitor.visit_none(),
            TAG_SOME => visitor.visit_some(self),
            other => Err(BinCodecError(format!("expected Option tag, got {other}"))),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, BinCodecError> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, BinCodecError> {
        let tag = self.readU8()?;
        match tag {
            TAG_ENUM_UNIT | TAG_ENUM_NEWTYPE | TAG_ENUM_TUPLE | TAG_ENUM_STRUCT => {
                let variant = self.readRawStr()?;
                visitor.visit_enum(EnumReader { de: self, tag, variant })
            }
            other => Err(BinCodecError(format!("expected Enum tag, got {other}"))),
        }
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct seq tuple tuple_struct map struct
        identifier ignored_any
    }
}
