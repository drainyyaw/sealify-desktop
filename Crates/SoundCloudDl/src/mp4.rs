use crate::error::{Error, Result};
use std::io::{Seek, SeekFrom, Write};

#[derive(Debug, Clone, Copy)]
pub struct BoxInfo {
    pub kind: [u8; 4],
    pub start: usize,
    pub size: usize,
    pub head: usize,
}

pub fn boxes<F>(buf: &[u8], mut f: F) -> Result<()>
where
    F: FnMut(&BoxInfo, &[u8]) -> Result<()>,
{
    let mut pos = 0usize;
    while pos + 8 <= buf.len() {
        let size32 = u32::from_be_bytes(buf[pos..pos + 4].try_into().unwrap()) as usize;
        let (size, head) = if size32 == 1 {
            if pos + 16 > buf.len() {
                return Err(Error::Mux("truncated largesize box".into()));
            }
            let size64 = u64::from_be_bytes(buf[pos + 8..pos + 16].try_into().unwrap()) as usize;
            (size64, 16)
        } else if size32 == 0 {
            (buf.len() - pos, 8)
        } else {
            (size32, 8)
        };
        if size < head || size > buf.len() - pos {
            return Err(Error::Mux(format!(
                "box {:?} at {pos:#x} claims {size} bytes",
                &buf[pos + 4..pos + 8]
            )));
        }
        let info = BoxInfo {
            kind: buf[pos + 4..pos + 8].try_into().unwrap(),
            start: pos,
            size,
            head,
        };
        f(&info, &buf[pos + head..pos + size])?;
        pos += size;
    }
    Ok(())
}

fn be32(b: &[u8], off: usize) -> u32 {
    if off + 4 > b.len() {
        return 0;
    }
    u32::from_be_bytes(b[off..off + 4].try_into().unwrap())
}

pub struct InitInfo {
    pub ftyp: Vec<u8>,
    pub sample_entry: Vec<u8>,
    pub timescale: u32,
    pub track_id: u32,
}

pub fn parse_init(init: &[u8]) -> Result<InitInfo> {
    let mut ftyp = None;
    let mut sample_entry = None;
    let mut timescale = None;
    let mut track_id = None;

    boxes(init, |box_, payload| match &box_.kind {
        b"ftyp" => {
            ftyp = Some(init[box_.start..box_.start + box_.size].to_vec());
            Ok(())
        }
        b"moov" => boxes(payload, |trak, trak_payload| {
            if &trak.kind == b"trak" {
                let mut found = false;
                parse_trak(
                    trak_payload,
                    &mut timescale,
                    &mut track_id,
                    &mut sample_entry,
                    &mut found,
                )?;
            }
            Ok(())
        }),
        _ => Ok(()),
    })?;

    let ftyp = ftyp.ok_or_else(|| Error::Mux("init: missing ftyp".into()))?;
    let sample_entry = match sample_entry {
        Some(entry) => entry,
        None => return Err(Error::Mux("init: no audio sample entry".into())),
    };
    if sample_entry.get(4..8) != Some(b"mp4a") || timescale == Some(0) {
        return Err(Error::Mux("init: expected clear AAC audio".into()));
    }
    let timescale = timescale.unwrap_or(44100);
    let track_id = track_id.unwrap_or(1);
    Ok(InitInfo {
        ftyp,
        sample_entry,
        timescale,
        track_id,
    })
}

fn parse_trak(
    trak: &[u8],
    timescale: &mut Option<u32>,
    track_id: &mut Option<u32>,
    sample_entry: &mut Option<Vec<u8>>,
    audio_found: &mut bool,
) -> Result<()> {
    boxes(trak, |box_, payload| match &box_.kind {
        b"tkhd" => {
            *track_id = Some(be32(payload, 12));
            Ok(())
        }
        b"mdia" => boxes(payload, |d, dpayload| match &d.kind {
            b"mdhd" => {
                *timescale = Some(be32(dpayload, 12));
                Ok(())
            }
            b"hdlr" => {
                let handler = payload_get(dpayload, 8..12);
                if handler == b"soun" {
                    *audio_found = true;
                }
                Ok(())
            }
            b"minf" => {
                if sample_entry.is_none() {
                    *sample_entry = sample_entry_from_minf(dpayload);
                    if sample_entry.is_some() {
                        *audio_found = true;
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }),
        _ => Ok(()),
    })
}

fn payload_get(p: &[u8], range: std::ops::Range<usize>) -> &[u8] {
    if range.end <= p.len() { &p[range] } else { &[] }
}

fn sample_entry_from_minf(minf: &[u8]) -> Option<Vec<u8>> {
    let mut out: Option<Vec<u8>> = None;
    let _ = boxes(minf, |box_, payload| {
        if &box_.kind == b"stbl" {
            let _ = boxes(payload, |s, spayload| {
                if &s.kind == b"stsd" {
                    let count = be32(spayload, 4);
                    if count == 0 || spayload.len() < 16 {
                        return Ok(());
                    }
                    let size = be32(spayload, 8) as usize;
                    if size >= 8 && 8 + size <= spayload.len() {
                        out = Some(spayload[8..8 + size].to_vec());
                    }
                }
                Ok(())
            });
        }
        Ok(())
    });
    out
}

pub struct Sample {
    pub data: Vec<u8>,
    pub duration: u32,
}

pub fn parse_fragment(fragment: &[u8]) -> Result<Vec<Sample>> {
    let (mut offset, sizes) = fragment_layout(fragment)?;
    Ok(sizes
        .into_iter()
        .map(|s| {
            let start = offset;
            offset += s.size as usize;
            Sample {
                data: fragment[start..offset].to_vec(),
                duration: s.duration,
            }
        })
        .collect())
}

struct Entry {
    size: u32,
    duration: u32,
}

fn fragment_layout(fragment: &[u8]) -> Result<(usize, Vec<Entry>)> {
    let mut moof = None;
    let mut mdat = None;
    boxes(fragment, |box_, _| {
        match &box_.kind {
            b"moof" => moof = Some(box_.start),
            b"mdat" => mdat = Some((box_.start + box_.head, box_.start + box_.size)),
            _ => {}
        }
        Ok(())
    })?;
    let moof_start = moof.ok_or_else(|| Error::Mux("fragment: missing moof".into()))?;
    let (mdat_start, mdat_end) = mdat.ok_or_else(|| Error::Mux("fragment: missing mdat".into()))?;

    let mut default_dur = 0u32;
    let mut default_size = 0u32;
    let mut data_offset: Option<i32> = None;
    let mut sizes = Vec::new();
    let mut sample_count = 0usize;

    boxes(fragment, |box_, payload| {
        if &box_.kind != b"moof" {
            return Ok(());
        }
        boxes(payload, |traf, traf_payload| {
            if &traf.kind != b"traf" {
                return Ok(());
            }
            boxes(traf_payload, |t, tpayload| match &t.kind {
                b"tfhd" => {
                    let flags = be32(tpayload, 0) & 0x00ff_ffff;
                    let mut pos = 8usize;
                    if flags & 0x000001 != 0 {
                        pos += 8; // base_data_offset
                    }
                    if flags & 0x000002 != 0 {
                        pos += 4; // sample_description_index
                    }
                    if flags & 0x000008 != 0 {
                        default_dur = be32(tpayload, pos);
                        pos += 4;
                    }
                    if flags & 0x000010 != 0 {
                        default_size = be32(tpayload, pos);
                    }
                    Ok(())
                }
                b"trun" => {
                    let flags = be32(tpayload, 0) & 0x00ff_ffff;
                    let count = be32(tpayload, 4) as usize;
                    if count == 0 || count > mdat_end - mdat_start || !sizes.is_empty() {
                        return Err(Error::Mux("fragment: unsupported sample count".into()));
                    }
                    let mut pos = 8usize;
                    if flags & 0x000001 != 0 {
                        if pos + 4 <= tpayload.len() {
                            data_offset = Some(i32::from_be_bytes(
                                tpayload[pos..pos + 4].try_into().unwrap(),
                            ));
                        }
                        pos += 4;
                    }
                    if flags & 0x000004 != 0 {
                        pos += 4; // first_sample_flags
                    }
                    sample_count = count;
                    for _ in 0..count {
                        let mut duration = default_dur;
                        let mut size = default_size;
                        if flags & 0x000100 != 0 {
                            duration = be32(tpayload, pos);
                            pos += 4;
                        }
                        if flags & 0x000200 != 0 {
                            size = be32(tpayload, pos);
                            pos += 4;
                        }
                        if flags & 0x000400 != 0 {
                            pos += 4; // sample_flags
                        }
                        if flags & 0x000800 != 0 {
                            pos += 4;
                        }
                        if pos > tpayload.len() || size == 0 {
                            return Err(Error::Mux("fragment: invalid sample".into()));
                        }
                        sizes.push(Entry { size, duration });
                    }
                    Ok(())
                }
                _ => Ok(()),
            })
        })
    })?;

    if sample_count == 0 || sizes.len() != sample_count {
        return Err(Error::Mux(format!(
            "fragment: bad trun (count {sample_count}, sizes {})",
            sizes.len()
        )));
    }

    let first = match data_offset {
        Some(dst) => moof_start
            .checked_add_signed(dst as isize)
            .ok_or_else(|| Error::Mux("fragment: invalid offset".into()))?,
        None => mdat_start,
    };
    let length: usize = sizes.iter().map(|s| s.size as usize).sum();
    if first < mdat_start || first > mdat_end || length > mdat_end - first {
        return Err(Error::Mux("fragment: samples outside mdat".into()));
    }
    Ok((first, sizes))
}

fn push_box(out: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}

pub struct MuxOutput {
    pub bytes: Vec<u8>,
    pub total_ticks: u64,
    pub duration_ms: u64,
}

pub fn remux(init: &[u8], fragments: &[Vec<u8>]) -> Result<MuxOutput> {
    let mut mux = Remuxer::new(init)?;
    for fragment in fragments {
        mux.push(fragment)?;
    }
    mux.finish()
}

pub(crate) struct Remuxer<'a> {
    info: InitInfo,
    samples: Vec<Entry>,
    bytes: Vec<u8>,
    file: Option<&'a mut std::fs::File>,
    written: usize,
}

impl<'a> Remuxer<'a> {
    pub(crate) fn new(init: &[u8]) -> Result<Self> {
        Ok(Self {
            info: parse_init(init)?,
            samples: Vec::new(),
            bytes: Vec::new(),
            file: None,
            written: 0,
        })
    }

    pub(crate) fn write_to(&mut self, file: &'a mut std::fs::File) -> Result<()> {
        file.rewind()?;
        file.set_len(0)?;
        file.write_all(&self.info.ftyp)?;
        file.write_all(b"\0\0\0\0mdat")?;
        self.file = Some(file);
        Ok(())
    }

    pub(crate) fn push(&mut self, fragment: &[u8]) -> Result<()> {
        let (first, entries) = fragment_layout(fragment)?;
        let len: usize = entries.iter().map(|s| s.size as usize).sum();
        if self.written + len + 8 > u32::MAX as usize
            || self.samples.len() + entries.len() > 5_000_000
        {
            return Err(Error::Mux("audio too large for mdat".into()));
        }
        let payload = &fragment[first..first + len];
        if let Some(file) = self.file.as_mut() {
            file.write_all(payload)?;
        } else {
            self.bytes.extend_from_slice(payload);
        }
        self.written += len;
        self.samples.extend(entries);
        Ok(())
    }

    pub(crate) fn finish(self) -> Result<MuxOutput> {
        let Self {
            info,
            samples,
            mut bytes,
            file,
            written,
        } = self;
        if samples.is_empty() {
            return Err(Error::Mux("no samples in stream".into()));
        }
        let timescale = info.timescale;
        let total_ticks: u64 = samples
            .iter()
            .map(|s| {
                if s.duration == 0 {
                    1024
                } else {
                    u64::from(s.duration)
                }
            })
            .sum();
        let duration_ms = total_ticks * 1000 / u64::from(timescale);
        if let Some(file) = file {
            let offset = info.ftyp.len() + 8;
            let moov = build_moov(&info, &samples, timescale, offset)?;
            file.write_all(&moov)?;
            file.seek(SeekFrom::Start(info.ftyp.len() as u64))?;
            file.write_all(&((written + 8) as u32).to_be_bytes())?;
            file.seek(SeekFrom::End(0))?;
            return Ok(MuxOutput {
                bytes,
                total_ticks,
                duration_ms,
            });
        }
        let offset = info.ftyp.len() + build_moov(&info, &samples, timescale, 0)?.len() + 8;
        let moov = build_moov(&info, &samples, timescale, offset)?;
        let len = bytes.len();
        bytes.resize(len + offset, 0);
        bytes.copy_within(0..len, offset);
        bytes[..info.ftyp.len()].copy_from_slice(&info.ftyp);
        bytes[info.ftyp.len()..offset - 8].copy_from_slice(&moov);
        bytes[offset - 8..offset - 4].copy_from_slice(&((len + 8) as u32).to_be_bytes());
        bytes[offset - 4..offset].copy_from_slice(b"mdat");
        Ok(MuxOutput {
            bytes,
            total_ticks,
            duration_ms,
        })
    }
}

fn build_moov(
    info: &InitInfo,
    samples: &[Entry],
    timescale: u32,
    mdat_payload_offset: usize,
) -> Result<Vec<u8>> {
    let count = samples.len() as u32;
    let mut total_ticks: u64 = 0;
    for s in samples {
        total_ticks += (if s.duration == 0 { 1024 } else { s.duration }) as u64;
    }
    let track_dur = total_ticks.min(u32::MAX as u64) as u32;
    let movie_dur = (total_ticks * 1000 / timescale.max(1) as u64).min(u32::MAX as u64) as u32;
    let _ = movie_dur; // used inside mvhd below

    let mut mvhd = Vec::new();
    mvhd.extend_from_slice(&[0, 0, 0, 0]); // version+flags
    push_u32(&mut mvhd, 0); // creation
    push_u32(&mut mvhd, 0); // modification
    push_u32(&mut mvhd, 1000); // timescale
    push_u32(&mut mvhd, movie_dur); // duration
    push_u32(&mut mvhd, 0x0001_0000); // rate
    push_u16(&mut mvhd, 0x0100); // volume
    push_u16(&mut mvhd, 0);
    push_u32(&mut mvhd, 0);
    push_u32(&mut mvhd, 0);
    for v in [
        0x0001_0000u32,
        0,
        0,
        0,
        0x0001_0000u32,
        0,
        0,
        0,
        0x4000_0000u32,
    ] {
        push_u32(&mut mvhd, v);
    }
    for _ in 0..6 {
        push_u32(&mut mvhd, 0); // pre_defined
    }
    push_u32(&mut mvhd, 2); // next_track_id

    let mut tkhd = Vec::new();
    tkhd.extend_from_slice(&[0, 0, 0, 0x07]); // version+flags (in movie/enabled)
    push_u32(&mut tkhd, 0);
    push_u32(&mut tkhd, 0);
    push_u32(&mut tkhd, info.track_id);
    push_u32(&mut tkhd, 0); // reserved
    push_u32(&mut tkhd, movie_dur);
    for _ in 0..2 {
        push_u32(&mut tkhd, 0);
    }
    push_u16(&mut tkhd, 0); // layer
    push_u16(&mut tkhd, 0); // alternate group
    push_u16(&mut tkhd, 0x0100); // volume
    push_u16(&mut tkhd, 0);
    tkhd.extend_from_slice(
        &[
            0x0001_0000u32,
            0,
            0,
            0,
            0x0001_0000u32,
            0,
            0,
            0,
            0x4000_0000u32,
        ]
        .iter()
        .flat_map(|v| v.to_be_bytes())
        .collect::<Vec<u8>>(),
    );
    push_u32(&mut tkhd, 0); // width
    push_u32(&mut tkhd, 0); // height

    let mut mdhd = Vec::new();
    mdhd.extend_from_slice(&[0, 0, 0, 0]);
    mdhd.extend_from_slice(&0u64.to_be_bytes());
    mdhd.extend_from_slice(&0u64.to_be_bytes());
    push_u32(&mut mdhd, timescale);
    push_u32(&mut mdhd, track_dur);
    push_u16(&mut mdhd, 0x55c4); // language "und"
    push_u16(&mut mdhd, 0);

    let mut hdlr = Vec::new();
    hdlr.extend_from_slice(&[0, 0, 0, 0]);
    push_u32(&mut hdlr, 0);
    hdlr.extend_from_slice(b"soun");
    hdlr.extend_from_slice(&[0u8; 12]);
    hdlr.extend_from_slice(b"SoundHandler");
    hdlr.push(0);

    let smhd_payload = {
        let mut b = Vec::new();
        push_u32(&mut b, 0);
        push_u16(&mut b, 0);
        push_u16(&mut b, 0);
        b
    };
    let smhd = {
        let mut b = Vec::new();
        push_box(&mut b, b"smhd", &smhd_payload);
        b
    };
    let url_payload = {
        let mut b = Vec::new();
        push_u32(&mut b, 0); // version+flags
        push_u32(&mut b, 1); // self-contained
        b
    };
    let url_box = {
        let mut b = Vec::new();
        push_box(&mut b, b"url ", &url_payload);
        b
    };
    let dref_payload = {
        let mut b = Vec::new();
        push_u32(&mut b, 0);
        push_u32(&mut b, 1); // entry_count
        b.extend_from_slice(&url_box);
        b
    };
    let dref = {
        let mut b = Vec::new();
        push_box(&mut b, b"dref", &dref_payload);
        b
    };
    let dinf = {
        let mut b = Vec::new();
        push_box(&mut b, b"dinf", &dref);
        b
    };

    let mut stsd_payload = Vec::new();
    push_u32(&mut stsd_payload, 0);
    push_u32(&mut stsd_payload, 1); // entry_count
    stsd_payload.extend_from_slice(&info.sample_entry);
    let stsd = {
        let mut b = Vec::new();
        push_box(&mut b, b"stsd", &stsd_payload);
        b
    };

    let mut runs: Vec<(u32, u32)> = Vec::new(); // (count, delta)
    for s in samples {
        let dur = if s.duration == 0 { 1024 } else { s.duration };
        if let Some(last) = runs.last_mut()
            && last.1 == dur
        {
            last.0 += 1;
            continue;
        }
        runs.push((1, dur));
    }
    let stts_payload = {
        let mut b = Vec::new();
        push_u32(&mut b, 0);
        push_u32(&mut b, runs.len() as u32);
        for (cnt, delta) in &runs {
            push_u32(&mut b, *cnt);
            push_u32(&mut b, *delta);
        }
        b
    };
    let stts = {
        let mut b = Vec::new();
        push_box(&mut b, b"stts", &stts_payload);
        b
    };

    let stsc_payload = {
        let mut b = Vec::new();
        push_u32(&mut b, 0);
        push_u32(&mut b, 1); // entry_count
        push_u32(&mut b, 1); // first_chunk
        push_u32(&mut b, count); // samples_per_chunk
        push_u32(&mut b, 1); // sample_description_index
        b
    };
    let stsc = {
        let mut b = Vec::new();
        push_box(&mut b, b"stsc", &stsc_payload);
        b
    };

    let stsz_payload = {
        let mut b = Vec::new();
        push_u32(&mut b, 0);
        push_u32(&mut b, 0); // sample_size = 0 (varies)
        push_u32(&mut b, count);
        for s in samples {
            push_u32(&mut b, s.size);
        }
        b
    };
    let stsz = {
        let mut b = Vec::new();
        push_box(&mut b, b"stsz", &stsz_payload);
        b
    };

    let stco_payload = {
        let mut b = Vec::new();
        push_u32(&mut b, 0);
        push_u32(&mut b, 1); // entry_count
        push_u32(&mut b, mdat_payload_offset as u32);
        b
    };
    let stco = {
        let mut b = Vec::new();
        push_box(&mut b, b"stco", &stco_payload);
        b
    };

    let stbl_payload = {
        let mut b = Vec::new();
        b.extend_from_slice(&stsd);
        b.extend_from_slice(&stts);
        b.extend_from_slice(&stsc);
        b.extend_from_slice(&stsz);
        b.extend_from_slice(&stco);
        b
    };
    let stbl = {
        let mut b = Vec::new();
        push_box(&mut b, b"stbl", &stbl_payload);
        b
    };

    let minf_payload = {
        let mut b = Vec::new();
        b.extend_from_slice(&smhd);
        b.extend_from_slice(&dinf);
        b.extend_from_slice(&stbl);
        b
    };
    let minf = {
        let mut b = Vec::new();
        push_box(&mut b, b"minf", &minf_payload);
        b
    };

    let mdia_payload = {
        let mut b = Vec::new();
        b.extend_from_slice(&mdhd_box(info, timescale, track_dur));
        {
            let mut h = Vec::new();
            push_box(&mut h, b"hdlr", &hdlr);
            b.extend_from_slice(&h);
        }
        b.extend_from_slice(&minf);
        b
    };
    let mdia = {
        let mut b = Vec::new();
        push_box(&mut b, b"mdia", &mdia_payload);
        b
    };

    let trak_payload = {
        let mut b = Vec::new();
        push_box(&mut b, b"tkhd", &tkhd);
        b.extend_from_slice(&mdia);
        b
    };
    let trak = {
        let mut b = Vec::new();
        push_box(&mut b, b"trak", &trak_payload);
        b
    };

    let mvhd_box = {
        let mut b = Vec::new();
        push_box(&mut b, b"mvhd", &mvhd);
        b
    };

    let moov_payload = {
        let mut b = Vec::new();
        b.extend_from_slice(&mvhd_box);
        b.extend_from_slice(&trak);
        b
    };
    let moov = {
        let mut b = Vec::new();
        push_box(&mut b, b"moov", &moov_payload);
        b
    };
    let _ = mdhd;
    Ok(moov)
}

fn mdhd_box(_info: &InitInfo, timescale: u32, track_dur: u32) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&[0, 0, 0, 0]); // version+flags
    push_u32(&mut b, 0); // creation
    push_u32(&mut b, 0); // modification
    push_u32(&mut b, timescale);
    push_u32(&mut b, track_dur);
    push_u16(&mut b, 0x55c4);
    push_u16(&mut b, 0);
    let mut out = Vec::new();
    push_box(&mut out, b"mdhd", &b);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_output_keeps_the_same_audio_and_offsets() {
        let init = include_bytes!("../tests/fixtures/init.mp4");
        let segments = [
            include_bytes!("../tests/fixtures/data000.m4s").as_slice(),
            include_bytes!("../tests/fixtures/data001.m4s").as_slice(),
        ];
        let mut temp = tempfile::NamedTempFile::new().unwrap();
        let mut writer = Remuxer::new(init).unwrap();
        writer.write_to(temp.as_file_mut()).unwrap();
        for segment in segments {
            writer.push(segment).unwrap();
        }
        let result = writer.finish().unwrap();
        assert!(result.bytes.is_empty());
        let file = std::fs::read(temp.path()).unwrap();
        let mut payload = Vec::new();
        for fragment in segments {
            for s in parse_fragment(fragment).unwrap() {
                payload.extend(s.data);
            }
        }
        let offset = parse_init(init).unwrap().ftyp.len() + 8;
        assert_eq!(&file[offset..offset + payload.len()], payload);
        let stco = file.windows(4).position(|w| w == b"stco").unwrap();
        assert_eq!(be32(&file, stco + 12) as usize, offset);
        assert_eq!(be32(&file, offset - 8) as usize, payload.len() + 8);
        assert!(result.duration_ms > 19_000);
    }

    #[test]
    fn truncated_fragment_is_rejected() {
        let bytes = include_bytes!("../tests/fixtures/data000.m4s");
        for n in [0, 1, 7, 64, 100, bytes.len() - 1] {
            assert!(parse_fragment(&bytes[..n]).is_err());
        }
    }

    #[test]
    fn boxes_walks_nested() {
        let mut buf = Vec::new();
        push_box(&mut buf, b"ftyp", &[1, 2, 3, 4]);
        let mut found = Vec::new();
        boxes(&buf, |b, _| {
            found.push(b.kind);
            Ok(())
        })
        .unwrap();
        assert_eq!(found, vec![*b"ftyp"]);
    }
}
