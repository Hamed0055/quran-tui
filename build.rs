#[path = "src/fold.rs"]
mod fold;
#[allow(dead_code)]
#[path = "src/reference.rs"]
mod reference;
use anyhow::{ensure, Result};
use fold::fold;
use reference::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
#[derive(Deserialize)]
struct Source {
    metadata: serde_json::Value,
    surahs: Vec<Surah>,
}
#[derive(Deserialize)]
struct Surah {
    number: usize,
    name: String,
    ayahs: Vec<Ayah>,
}
#[derive(Deserialize)]
struct Ayah {
    number: usize,
    text: String,
}
pub struct Verse {
    pub text: [String; 3],
    pub index: [String; 3],
}
pub struct Chapter {
    pub name: String,
    pub opening: String,
    pub verses: Vec<Verse>,
}
pub struct Book(pub Vec<Chapter>);
fn verify(value: impl Serialize, hash: &str) -> Result<()> {
    ensure!(
        format!("{:x}", Sha256::digest(serde_json::to_vec(&value)?)) == hash,
        "Text differs from the verified edition"
    );
    Ok(())
}
impl Book {
    pub fn load(bytes: &[u8]) -> Result<Self> {
        let source: Source = serde_json::from_slice(bytes)?;
        ensure!(
            source.metadata["source"] == "Tanzil Project" && source.surahs.len() == 114,
            "Expected the Tanzil Quran"
        );
        verify(
            source
                .surahs
                .iter()
                .map(|s| {
                    (
                        s.number,
                        &s.name,
                        s.ayahs
                            .iter()
                            .map(|a| (a.number, &a.text))
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>(),
            "37f265fa61d4a3a09f197b235eceafd0fb964bed6a4a30fb6085e0fb42ba7a25",
        )?;
        let en: BTreeMap<String, String> =
            serde_json::from_str(include_str!("assets/english.json"))?;
        let roman: Vec<Vec<String>> = serde_json::from_str(include_str!("assets/roman.json"))?;
        let english = COUNTS
            .iter()
            .enumerate()
            .map(|(i, &count)| {
                (1..=count)
                    .map(|a| en.get(&format!("{}:{a}", i + 1)))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        verify(
            &english,
            "d0447107357a60c0b12c6cc5cac6e65b54e9ce04052aa3b6aad4552ac03de1dc",
        )?;
        verify(
            &roman,
            "f0615bebee6dc60c35574e01e7eced522f08c69923d8264d64d72ad60b9cf27d",
        )?;
        let mut chapters = vec![];
        for s in source.surahs {
            let mut opening = String::new();
            let mut verses = vec![];
            for a in s.ayahs {
                if a.number == 0 {
                    opening = a.text;
                    continue;
                }
                let mut text = a.text;
                if matches!(s.number, 95 | 97) && a.number == 1 {
                    let i = text.match_indices(' ').nth(3).unwrap().0;
                    opening = text[..i].into();
                    text = text[i + 1..].into();
                }
                let text = [
                    text,
                    english[s.number - 1][a.number - 1].unwrap().clone(),
                    roman[s.number - 1][a.number - 1].clone(),
                ];
                let index = text.each_ref().map(|s| fold(s));
                verses.push(Verse { text, index });
            }
            chapters.push(Chapter {
                name: s.name,
                opening,
                verses,
            });
        }
        Ok(Book(chapters))
    }
}
fn main() -> Result<()> {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-changed=src/reference.rs");
    println!("cargo:rerun-if-changed=src/fold.rs");
    let b = Book::load(include_bytes!("assets/arabic.json"))?;
    let mut text = String::new();
    let mut offsets = Vec::new();
    let mut starts = Vec::new();
    let mut push = |s: &str| {
        offsets.push(text.len() as u32);
        text.push_str(s)
    };
    for c in &b.0 {
        push(&c.name);
        push(&c.opening)
    }
    let mut row = 0;
    for (i, c) in b.0.iter().enumerate() {
        assert_eq!(c.verses.len(), COUNTS[i]);
        starts.extend_from_slice(&(row as u32).to_le_bytes()[..3]);
        for v in &c.verses {
            for t in &v.text {
                push(t)
            }
            row += 1;
        }
    }
    assert_eq!(row, 6236);
    // Store each normalized word once with the sorted fields containing it.
    // Consecutive occurrences in one field need only one posting.
    let mut postings: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (field, text) in
        b.0.iter()
            .flat_map(|c| &c.verses)
            .flat_map(|v| &v.index)
            .enumerate()
    {
        for word in text.split_whitespace() {
            let list = postings.entry(word).or_default();
            if list.last() != Some(&field) {
                list.push(field);
            }
        }
    }
    let mut dictionary = String::new();
    let mut tokens = Vec::new();
    for (word, list) in postings {
        dictionary.push_str(word);
        dictionary.push('\n');
        let mut prev = 0;
        let start = tokens.len();
        tokens.extend_from_slice(&[0, 0]);
        for field in list {
            let mut delta = field - prev;
            while delta >= 128 {
                tokens.push(delta as u8 | 128);
                delta >>= 7;
            }
            tokens.push(delta as u8);
            prev = field;
        }
        let len = u16::try_from(tokens.len() - start - 2)?;
        tokens[start..start + 2].copy_from_slice(&len.to_le_bytes());
    }
    offsets.push(text.len() as u32);
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let mut index = starts;
    for n in offsets {
        assert!(n < 1 << 24);
        index.extend_from_slice(&n.to_le_bytes()[..3])
    }
    let hash = Sha256::new()
        .chain_update(&index)
        .chain_update(&text)
        .chain_update(&dictionary)
        .chain_update(&tokens)
        .finalize();
    std::fs::write(out.join("offsets"), index)?;
    std::fs::write(out.join("words"), dictionary)?;
    std::fs::write(out.join("tokens"), tokens)?;
    std::fs::write(out.join("text"), text)?;
    std::fs::write(out.join("digest"), hash)?;
    Ok(())
}
