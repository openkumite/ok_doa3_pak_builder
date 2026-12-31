//! Plays a movie of the disc: its pictures are decoded when they are due. The sound runs by itself.
use crate::{Film, ui};
use anyhow::{Context, Result};
use kumite_sdk as sdk;
use ok_doa3_converter::mpeg::{Decoder, Kind, PIECE};

/// So many pictures are decoded for one of the screen's at most: who is late catches up in the next.
const ATONCE: usize = 3;

pub struct Movie {
    pub id: String,
    file: String,
    /// How many bytes each picture has, and its kind; which one is next, in which of the files, and where it begins.
    list: Vec<(u32, Kind)>,
    next: usize,
    piece: usize,
    at: u64,
    /// How many have been shown (or left out).
    shown: usize,
    each: f32,
    decoder: Decoder,
    rgba: Vec<u8>,
}
impl Movie {
    pub fn open(film: &Film) -> Result<Self> {
        let list = crate::read(&format!("{}.pictures", film.file))?;
        let list = list.as_chunks::<4>().0.iter().map(|b| {
            let n = u32::from_le_bytes(*b);
            Some((n >> 2, Kind::of((n & 3) as u8)?))
        });
        let list: Vec<_> = list.collect::<Option<_>>().context("a movie's list of pictures")?;
        Ok(Self {
            id: film.id.clone(),
            file: format!("assets/{}", film.file),
            each: film.seconds / list.len().max(1) as f32,
            list,
            next: 0,
            piece: 0,
            at: 0,
            shown: 0,
            decoder: Decoder::new(),
            rgba: vec![],
        })
    }
    /// Up to what is seen `seconds` after the start. True: there is a new picture (`ui::MOVIE`).
    pub fn play(&mut self, seconds: f32) -> Result<bool> {
        let due = ((seconds / self.each) as usize + 1).min(self.list.len());
        let mut new = false;
        let mut left = ATONCE;
        while self.shown < due && left > 0 {
            let Some(&(size, kind)) = self.list.get(self.next) else {
                // (the last one waits for no other)
                self.decoder.rgba(self.decoder.last(), &mut self.rgba);
                (self.shown, new) = (self.list.len(), true);
                break;
            };
            if self.at > 0 && self.at + u64::from(size) > PIECE as u64 {
                (self.piece, self.at) = (self.piece + 1, 0);
            }
            // nothing is made from one in between: who is late leaves it out
            let skip = kind == Kind::Between && self.shown + 1 < due;
            if skip {
                self.shown += 1;
            } else {
                left -= 1;
                let file = format!("{}_{:02}.m1v", self.file, self.piece);
                let data = sdk::file_part(&file, self.at, size).context("a movie that ends early")?;
                if let Some(p) = self.decoder.decode(&data)? {
                    self.shown += 1;
                    if self.shown == due || left == 0 {
                        let p = p.clone();
                        self.decoder.rgba(&p, &mut self.rgba);
                        new = true;
                    }
                }
            }
            self.at += u64::from(size);
            self.next += 1;
        }
        if new {
            let size = self.decoder.size.map(|n| n as u32);
            sdk::texture(ui::MOVIE, size, true, &self.rgba);
        }
        Ok(new)
    }
}
