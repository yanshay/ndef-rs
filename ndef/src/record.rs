#[cfg(feature = "std")]
use std::io::Read;

#[cfg(not(feature = "std"))]
use no_std_io::io::Read;
#[cfg(not(feature = "std"))]
use alloc::{vec, vec::Vec};

use crate::*;
use crate::{error::NdefError, payload::*};
use anyhow::anyhow;

#[derive(Debug, Clone)]
pub struct NdefRecord {
    flags: RecordFlags,
    /// The Type Name Format (TNF) field of the record.
    tnf: TNF,
    /// The type field of the record.
    record_type: Vec<u8>,
    /// The ID field of the record.
    id: Option<Vec<u8>>,
    /// The payload field of the record.
    payload: Vec<u8>,
}

#[allow(dead_code)]
impl NdefRecord {
    pub fn builder() -> NdefRecordBuilder {
        NdefRecordBuilder::new()
    }
    pub fn flags(&self) -> RecordFlags {
        self.flags
    }

    pub fn tnf(&self) -> TNF {
        self.tnf
    }

    pub fn record_type(&self) -> &[u8] {
        &self.record_type
    }

    pub fn rtd(&self) -> Option<RTD> {
        RTD_PRE_DEFINED
            .iter()
            .find(|&r| r.0 == self.record_type.as_slice())
            .copied()
    }

    pub fn id(&self) -> Option<&[u8]> {
        self.id.as_deref()
    }

    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    pub fn clear_begin(&mut self) {
        self.flags.remove(RecordFlags::MB);
    }

    pub fn clear_start(&mut self) {
        self.flags.remove(RecordFlags::ME);
    }

    pub fn to_buffer(&self, flag: RecordFlags) -> Result<Vec<u8>> {
        let mut buffer: Vec<u8> = vec![];
        let mut rf = self.flags;
        if flag & RecordFlags::MB == RecordFlags::MB {
            rf |= RecordFlags::MB;
        } else {
            rf &= !RecordFlags::MB;
        }

        if flag & RecordFlags::ME == RecordFlags::ME {
            rf |= RecordFlags::ME;
        } else {
            rf &= !RecordFlags::ME;
        }

        let flag = rf.bits() | ((self.tnf as u8) & 0x07);
        buffer.push(flag);

        buffer.push(self.record_type.len() as u8);

        if self.flags & RecordFlags::SR == RecordFlags::SR {
            buffer.push(self.payload.len() as u8);
        } else {
            buffer.extend_from_slice(&(self.payload.len() as u32).to_be_bytes());
        }
        if let Some(id) = self.id.as_ref() {
            buffer.push((id.len() & 0xff) as u8);
        }
        buffer.extend_from_slice(&self.record_type);
        if let Some(id) = self.id.as_ref() {
            buffer.extend_from_slice(id);
        }
        buffer.extend_from_slice(self.payload());
        Ok(buffer)
    }
    pub(crate) fn decode(reader: &mut dyn Read) -> Result<Self> {
        // read flags byte
        let flags = {
            let mut buf = [0u8; 1];
            reader
                .read_exact(&mut buf)
                .map_err(|e| anyhow!("read error, {}", e))?;
            buf[0]
        };

        let tnf = TNF::from_repr(flags & 0x07) // TNF uses lower 3 bits
            .ok_or_else(|| NdefError::InvalidTnf)?;
        let flags = RecordFlags::from_bits_retain(flags);

        // read type length
        let type_len = {
            let mut buf = [0u8; 1];
            reader
                .read_exact(&mut buf)
                .map_err(|_| NdefError::InvalidTagLength)?;
            buf[0]
        };

        // read payload length
        let payload_len = if flags & RecordFlags::SR == RecordFlags::SR {
            let mut buf = [0u8; 1];
            reader
                .read_exact(&mut buf)
                .map_err(|_| NdefError::InvalidPayload)?;
            buf[0] as u32
        } else {
            // 4-byte big-endian
            let mut buf = [0u8; 4];
            reader
                .read_exact(&mut buf)
                .map_err(|_| NdefError::InvalidPayload)?;
            u32::from_be_bytes(buf)
        };

        // read id length if IL flag set
        let id_len = if flags & RecordFlags::IL == RecordFlags::IL {
            let mut buf = [0u8; 1];
            reader
                .read_exact(&mut buf)
                .map_err(|_| NdefError::InvalidId)?;
            buf[0]
        } else {
            0
        };

        // read type
        let mut record_type = vec![0u8; type_len as usize];
        reader
            .read_exact(&mut record_type)
            .map_err(|_| NdefError::InvalidRecordType)?;

        // read id
        let id = if id_len > 0 {
            let mut id_buf = vec![0u8; id_len as usize];
            reader
                .read_exact(&mut id_buf)
                .map_err(|_| NdefError::InvalidId)?;
            Some(id_buf)
        } else {
            None
        };

        // read payload
        let mut payload = vec![0u8; payload_len as usize];
        reader
            .read_exact(&mut payload)
            .map_err(|_| NdefError::InvalidPayload)?;

        Ok(Self {
            flags,
            tnf,
            id,
            record_type,
            payload,
        })
    }
}

pub struct NdefRecordBuilder {
    flags: RecordFlags,
    tnf: TNF,
    record_type: Vec<u8>,
    id: Option<Vec<u8>>,
    payload: Vec<u8>,
}

impl NdefRecordBuilder {
    fn new() -> Self {
        Self {
            flags: RecordFlags::empty(),
            tnf: TNF::Empty,
            record_type: vec![],
            id: None,
            payload: vec![],
        }
    }

    pub fn id(mut self, id: Vec<u8>) -> Self {
        if id.is_empty() {
            return self;
        }
        self.id = Some(id);
        self.flags |= RecordFlags::IL;
        self
    }

    pub fn tnf(mut self, tnf: TNF) -> Self {
        self.tnf = tnf;
        self
    }

    pub fn payload<P>(mut self, payload: &P) -> Self
    where
        P: RecordPayload,
    {
        self.record_type = payload.record_type().to_vec();
        self.payload = payload.payload().to_vec();
        if self.payload.len() < 256 {
            self.flags |= RecordFlags::SR;
        } else {
            self.flags &= !RecordFlags::SR;
        }
        self
    }

    pub fn build(self) -> Result<NdefRecord> {
        if self.tnf == TNF::Empty
            && (!self.payload.is_empty() || !self.record_type.is_empty() || self.id.is_some())
        {
            return Err(anyhow!("Invalid empty record").into());
        }
        if self.tnf == TNF::Empty {
            Ok(NdefRecord {
                flags: self.flags,
                tnf: self.tnf,
                record_type: vec![],
                id: None,
                payload: vec![],
            })
        } else {
            if self.record_type.len() > 0xff {
                return Err(anyhow!("record type too long").into());
            }
            if let Some(id) = self.id.as_ref() {
                if id.len() > 0xff {
                    return Err(anyhow!("record id too long").into());
                }
            }

            Ok(NdefRecord {
                flags: self.flags,
                tnf: self.tnf,
                record_type: self.record_type,
                id: self.id,
                payload: self.payload,
            })
        }
    }
}
