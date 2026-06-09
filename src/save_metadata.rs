//! Best-effort metadata extraction from Pokemon Game Boy battery saves.
//!
//! This parser is intentionally read-only and fail-closed: unsupported or invalid
//! bytes return an unavailable status instead of affecting upload/sync behavior.

const SAVE_SIZE: usize = 32 * 1024;
const NAME_LEN: usize = 11;
const PARTY_CAPACITY: usize = 6;

const GEN1_PLAYER_NAME: usize = 0x2598;
const GEN1_PLAYER_ID: usize = 0x2605;
const GEN1_PARTY: usize = 0x2F2C;
const GEN1_PARTY_NAMES: usize = GEN1_PARTY + 0x152;

const GEN2_PLAYER_NAME: usize = 0x200B;
const GEN2_PLAYER_ID_PRIMARY: usize = 0x2009;
const GEN2_PLAYER_ID_FALLBACK: usize = 0x2008;
const GEN2_PARTY_CRYSTAL: usize = 0x2865;
const GEN2_PARTY_GS: usize = 0x288A;
const GEN2_PARTY_NAMES_OFFSET: usize = 0x16A;

// Party member structs start after count(1) + species list(6) + terminator(1).
const PARTY_MON_BASE: usize = 8;
const MOVE_COUNT: usize = 4;

// Gen I party member struct (44 bytes).
const GEN1_MON_STRIDE: usize = 44;
const GEN1_MON_CUR_HP: usize = 0x01;
const GEN1_MON_STATUS: usize = 0x04;
const GEN1_MON_MOVES: usize = 0x08;
const GEN1_MON_LEVEL: usize = 0x21;
const GEN1_MON_MAX_HP: usize = 0x22;

// Gen II party member struct (48 bytes).
const GEN2_MON_STRIDE: usize = 48;
const GEN2_MON_HELD: usize = 0x01;
const GEN2_MON_MOVES: usize = 0x02;
const GEN2_MON_LEVEL: usize = 0x1F;
const GEN2_MON_STATUS: usize = 0x20;
const GEN2_MON_CUR_HP: usize = 0x22;
const GEN2_MON_MAX_HP: usize = 0x24;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveStatus {
    Loaded,
    Unsupported,
    Invalid,
    Missing,
}

impl SaveStatus {
    pub fn label(&self) -> &'static str {
        match self {
            SaveStatus::Loaded => "SAVE LOADED",
            SaveStatus::Unsupported => "SAVE UNKNOWN",
            SaveStatus::Invalid => "SAVE INVALID",
            SaveStatus::Missing => "NO SAVE",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameFamily {
    Gen1,
    Gen2,
}

impl GameFamily {
    pub fn label(&self) -> &'static str {
        match self {
            GameFamily::Gen1 => "GEN I",
            GameFamily::Gen2 => "GEN II",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PartyMember {
    pub slot: usize,
    /// Raw species value from the save (Gen I = internal index, Gen II = dex).
    pub species_index: u8,
    /// National Dex number when resolvable (0 = unknown), for names and sprites.
    pub dex: u16,
    pub name: String,
    pub level: Option<u8>,
    pub cur_hp: Option<u16>,
    pub max_hp: Option<u16>,
    pub status: Option<&'static str>,
    /// Held item id (Gen II only); resolve to a name with `pokemon_data::item_name`.
    pub held_item: Option<u8>,
    /// Move ids (Gen I/II); resolve with `pokemon_data::move_name`.
    pub moves: Vec<u8>,
}

impl PartyMember {
    /// Nickname if present, else the species name, else a numbered fallback.
    pub fn display_name(&self) -> String {
        if !self.name.is_empty() {
            self.name.clone()
        } else if self.dex != 0 {
            crate::pokemon_data::species_name(self.dex).to_string()
        } else {
            format!("MON{:03}", self.species_index)
        }
    }

    /// Canonical species name when the dex is known, else "?".
    pub fn species_label(&self) -> &'static str {
        crate::pokemon_data::species_name(self.dex)
    }
}

/// Decodes a Game Boy status-condition byte into a short label (None = healthy).
fn decode_status(byte: u8) -> Option<&'static str> {
    if byte & 0x07 != 0 {
        Some("SLP")
    } else if byte & 0x08 != 0 {
        Some("PSN")
    } else if byte & 0x10 != 0 {
        Some("BRN")
    } else if byte & 0x20 != 0 {
        Some("FRZ")
    } else if byte & 0x40 != 0 {
        Some("PAR")
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveMetadata {
    pub status: SaveStatus,
    pub family: Option<GameFamily>,
    pub trainer_name: Option<String>,
    pub player_id: Option<u16>,
    pub party: Vec<PartyMember>,
}

impl SaveMetadata {
    pub fn missing() -> Self {
        Self {
            status: SaveStatus::Missing,
            family: None,
            trainer_name: None,
            player_id: None,
            party: Vec::new(),
        }
    }

    pub fn unavailable(status: SaveStatus) -> Self {
        Self {
            status,
            family: None,
            trainer_name: None,
            player_id: None,
            party: Vec::new(),
        }
    }

    pub fn party_count(&self) -> usize {
        self.party.len()
    }
}

pub fn parse_save_metadata(bytes: &[u8], hint: Option<&str>) -> SaveMetadata {
    if bytes.is_empty() {
        return SaveMetadata::missing();
    }
    if bytes.len() < SAVE_SIZE {
        return SaveMetadata::unavailable(SaveStatus::Invalid);
    }

    let hint = hint.unwrap_or("").to_ascii_uppercase();
    let mut attempts: Vec<fn(&[u8]) -> Option<SaveMetadata>> = Vec::new();
    if hint.contains("CRYSTAL") || hint.contains("GOLD") || hint.contains("SILVER") {
        attempts.push(parse_gen2);
        attempts.push(parse_gen1);
    } else if hint.contains("RED") || hint.contains("BLUE") || hint.contains("YELLOW") {
        attempts.push(parse_gen1);
        attempts.push(parse_gen2);
    } else {
        attempts.push(parse_gen2);
        attempts.push(parse_gen1);
    }

    for parse in attempts {
        if let Some(meta) = parse(bytes) {
            return meta;
        }
    }

    SaveMetadata::unavailable(SaveStatus::Unsupported)
}

fn parse_gen1(bytes: &[u8]) -> Option<SaveMetadata> {
    let count = *bytes.get(GEN1_PARTY)?;
    if count > PARTY_CAPACITY as u8 {
        return None;
    }
    let species = bytes.get(GEN1_PARTY + 1..GEN1_PARTY + 1 + PARTY_CAPACITY)?;
    let terminator = *bytes.get(GEN1_PARTY + 1 + count as usize)?;
    if count < PARTY_CAPACITY as u8 && terminator != 0xFF {
        return None;
    }

    let trainer_name = nonempty(decode_pokemon_text(
        bytes.get(GEN1_PLAYER_NAME..GEN1_PLAYER_NAME + NAME_LEN)?,
    ));
    let player_id = read_u16_be(bytes, GEN1_PLAYER_ID);
    let party = parse_party(
        bytes,
        GEN1_PARTY_NAMES,
        GEN1_PARTY + PARTY_MON_BASE,
        species,
        count as usize,
        GameFamily::Gen1,
    );
    if trainer_name.is_none() && party.is_empty() {
        return None;
    }

    Some(SaveMetadata {
        status: SaveStatus::Loaded,
        family: Some(GameFamily::Gen1),
        trainer_name,
        player_id,
        party,
    })
}

fn parse_gen2(bytes: &[u8]) -> Option<SaveMetadata> {
    for party_base in [GEN2_PARTY_CRYSTAL, GEN2_PARTY_GS] {
        if let Some(meta) = parse_gen2_at(bytes, party_base) {
            return Some(meta);
        }
    }
    None
}

fn parse_gen2_at(bytes: &[u8], party_base: usize) -> Option<SaveMetadata> {
    let count = *bytes.get(party_base)?;
    if count > PARTY_CAPACITY as u8 {
        return None;
    }
    let species = bytes.get(party_base + 1..party_base + 1 + PARTY_CAPACITY)?;
    let terminator = *bytes.get(party_base + 1 + count as usize)?;
    if count < PARTY_CAPACITY as u8 && terminator != 0xFF {
        return None;
    }

    let trainer_name = nonempty(decode_pokemon_text(
        bytes.get(GEN2_PLAYER_NAME..GEN2_PLAYER_NAME + NAME_LEN)?,
    ));
    let player_id = read_u16_be(bytes, GEN2_PLAYER_ID_PRIMARY)
        .or_else(|| read_u16_be(bytes, GEN2_PLAYER_ID_FALLBACK));
    let party = parse_party(
        bytes,
        party_base + GEN2_PARTY_NAMES_OFFSET,
        party_base + PARTY_MON_BASE,
        species,
        count as usize,
        GameFamily::Gen2,
    );
    if trainer_name.is_none() && party.is_empty() {
        return None;
    }

    Some(SaveMetadata {
        status: SaveStatus::Loaded,
        family: Some(GameFamily::Gen2),
        trainer_name,
        player_id,
        party,
    })
}

fn parse_party(
    bytes: &[u8],
    names_base: usize,
    member_base: usize,
    species: &[u8],
    count: usize,
    family: GameFamily,
) -> Vec<PartyMember> {
    let mut out = Vec::new();
    for i in 0..count.min(PARTY_CAPACITY) {
        let species_index = species.get(i).copied().unwrap_or(0);
        if species_index == 0 || species_index == 0xFF {
            continue;
        }
        let start = names_base + i * NAME_LEN;
        let name = bytes
            .get(start..start + NAME_LEN)
            .map(decode_pokemon_text)
            .unwrap_or_default();

        let dex = match family {
            GameFamily::Gen1 => crate::pokemon_data::gen1_dex(species_index),
            GameFamily::Gen2 => species_index as u16,
        };

        let stride = match family {
            GameFamily::Gen1 => GEN1_MON_STRIDE,
            GameFamily::Gen2 => GEN2_MON_STRIDE,
        };
        let m = member_base + i * stride;

        let (level, cur_hp, max_hp, status, held_item, moves) = match family {
            GameFamily::Gen1 => (
                bytes.get(m + GEN1_MON_LEVEL).copied(),
                read_u16_be(bytes, m + GEN1_MON_CUR_HP),
                read_u16_be(bytes, m + GEN1_MON_MAX_HP),
                bytes
                    .get(m + GEN1_MON_STATUS)
                    .copied()
                    .and_then(decode_status),
                None,
                read_moves(bytes, m + GEN1_MON_MOVES),
            ),
            GameFamily::Gen2 => (
                bytes.get(m + GEN2_MON_LEVEL).copied(),
                read_u16_be(bytes, m + GEN2_MON_CUR_HP),
                read_u16_be(bytes, m + GEN2_MON_MAX_HP),
                bytes
                    .get(m + GEN2_MON_STATUS)
                    .copied()
                    .and_then(decode_status),
                bytes.get(m + GEN2_MON_HELD).copied().filter(|&i| i != 0),
                read_moves(bytes, m + GEN2_MON_MOVES),
            ),
        };

        out.push(PartyMember {
            slot: i + 1,
            species_index,
            dex,
            name,
            level,
            cur_hp,
            max_hp,
            status,
            held_item,
            moves,
        });
    }
    out
}

/// Reads up to four non-zero move ids from a party member struct.
fn read_moves(bytes: &[u8], offset: usize) -> Vec<u8> {
    let mut moves = Vec::new();
    for j in 0..MOVE_COUNT {
        match bytes.get(offset + j).copied() {
            Some(id) if id != 0 => moves.push(id),
            _ => {}
        }
    }
    moves
}

fn read_u16_be(bytes: &[u8], offset: usize) -> Option<u16> {
    let pair = bytes.get(offset..offset + 2)?;
    Some(u16::from_be_bytes([pair[0], pair[1]]))
}

fn nonempty(s: String) -> Option<String> {
    if s.trim().is_empty() {
        None
    } else {
        Some(s)
    }
}

pub fn decode_pokemon_text(bytes: &[u8]) -> String {
    let mut out = String::new();
    for &b in bytes {
        match b {
            0x50 | 0x00 | 0xFF => break,
            0x7F => out.push(' '),
            0x80..=0x99 => out.push((b'A' + (b - 0x80)) as char),
            0xA0..=0xB9 => out.push((b'a' + (b - 0xA0)) as char),
            0xE0 => out.push('\''),
            0xE3 => out.push('-'),
            0xE6 => out.push('?'),
            0xE7 => out.push('!'),
            0xE8 => out.push('.'),
            0xF6..=0xFE => out.push((b'0' + (b - 0xF6)) as char),
            b' '..=b'~' => out.push(b as char),
            _ => {}
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(s: &str) -> [u8; NAME_LEN] {
        let mut out = [0x50; NAME_LEN];
        for (i, ch) in s.chars().take(10).enumerate() {
            out[i] = match ch {
                'A'..='Z' => 0x80 + (ch as u8 - b'A'),
                'a'..='z' => 0xA0 + (ch as u8 - b'a'),
                '0'..='9' => 0xF6 + (ch as u8 - b'0'),
                ' ' => 0x7F,
                _ => 0xE6,
            };
        }
        out
    }

    #[test]
    fn decodes_pokemon_text() {
        let text = [0x91, 0x84, 0x83, 0x50, 0x80];
        assert_eq!(decode_pokemon_text(&text), "RED");
    }

    #[test]
    fn parses_gen1_party_detail() {
        let mut save = vec![0; SAVE_SIZE];
        save[GEN1_PARTY] = 1;
        save[GEN1_PARTY + 1] = 25; // internal index 25 -> Gastly (#92)
        save[GEN1_PARTY + 2] = 0xFF;
        let m = GEN1_PARTY + PARTY_MON_BASE;
        save[m + GEN1_MON_CUR_HP..m + GEN1_MON_CUR_HP + 2].copy_from_slice(&18u16.to_be_bytes());
        save[m + GEN1_MON_MAX_HP..m + GEN1_MON_MAX_HP + 2].copy_from_slice(&30u16.to_be_bytes());
        save[m + GEN1_MON_LEVEL] = 14;
        save[m + GEN1_MON_STATUS] = 0x08; // poison
        save[m + GEN1_MON_MOVES] = 1; // POUND
        save[m + GEN1_MON_MOVES + 1] = 0;
        save[GEN1_PARTY_NAMES..GEN1_PARTY_NAMES + NAME_LEN].copy_from_slice(&enc("SPOOK"));

        let meta = parse_save_metadata(&save, Some("POKEMON BLUE"));
        let mon = &meta.party[0];
        assert_eq!(mon.dex, 92);
        assert_eq!(mon.species_label(), "GASTLY");
        assert_eq!(mon.display_name(), "SPOOK");
        assert_eq!(mon.level, Some(14));
        assert_eq!(mon.cur_hp, Some(18));
        assert_eq!(mon.max_hp, Some(30));
        assert_eq!(mon.status, Some("PSN"));
        assert_eq!(mon.moves, vec![1]);
    }

    #[test]
    fn parses_gen2_party_detail() {
        let mut save = vec![0; SAVE_SIZE];
        save[GEN2_PARTY_CRYSTAL] = 1;
        save[GEN2_PARTY_CRYSTAL + 1] = 155; // Cyndaquil (#155)
        save[GEN2_PARTY_CRYSTAL + 2] = 0xFF;
        let m = GEN2_PARTY_CRYSTAL + PARTY_MON_BASE;
        save[m + GEN2_MON_HELD] = 1; // MASTER BALL
        save[m + GEN2_MON_MOVES] = 1; // POUND
        save[m + GEN2_MON_LEVEL] = 7;
        save[m + GEN2_MON_STATUS] = 0x40; // paralysis
        save[m + GEN2_MON_CUR_HP..m + GEN2_MON_CUR_HP + 2].copy_from_slice(&20u16.to_be_bytes());
        save[m + GEN2_MON_MAX_HP..m + GEN2_MON_MAX_HP + 2].copy_from_slice(&22u16.to_be_bytes());

        let meta = parse_save_metadata(&save, Some("POKEMON CRYSTAL"));
        let mon = &meta.party[0];
        assert_eq!(mon.dex, 155);
        assert_eq!(mon.species_label(), "CYNDAQUIL");
        assert_eq!(mon.level, Some(7));
        assert_eq!(mon.cur_hp, Some(20));
        assert_eq!(mon.max_hp, Some(22));
        assert_eq!(mon.status, Some("PAR"));
        assert_eq!(mon.held_item, Some(1));
        assert_eq!(mon.moves, vec![1]);
    }

    #[test]
    fn parses_gen1_metadata() {
        let mut save = vec![0; SAVE_SIZE];
        save[GEN1_PLAYER_NAME..GEN1_PLAYER_NAME + NAME_LEN].copy_from_slice(&enc("ASH"));
        save[GEN1_PLAYER_ID..GEN1_PLAYER_ID + 2].copy_from_slice(&12345u16.to_be_bytes());
        save[GEN1_PARTY] = 2;
        save[GEN1_PARTY + 1] = 25;
        save[GEN1_PARTY + 2] = 6;
        save[GEN1_PARTY + 3] = 0xFF;
        save[GEN1_PARTY_NAMES..GEN1_PARTY_NAMES + NAME_LEN].copy_from_slice(&enc("PIKACHU"));
        save[GEN1_PARTY_NAMES + NAME_LEN..GEN1_PARTY_NAMES + NAME_LEN * 2]
            .copy_from_slice(&enc("CHARIZARD"));

        let meta = parse_save_metadata(&save, Some("POKEMON YELLOW"));
        assert_eq!(meta.status, SaveStatus::Loaded);
        assert_eq!(meta.family, Some(GameFamily::Gen1));
        assert_eq!(meta.trainer_name.as_deref(), Some("ASH"));
        assert_eq!(meta.player_id, Some(12345));
        assert_eq!(meta.party_count(), 2);
        assert_eq!(meta.party[0].display_name(), "PIKACHU");
    }

    #[test]
    fn parses_gen2_crystal_metadata() {
        let mut save = vec![0; SAVE_SIZE];
        save[GEN2_PLAYER_NAME..GEN2_PLAYER_NAME + NAME_LEN].copy_from_slice(&enc("KRIS"));
        save[GEN2_PLAYER_ID_PRIMARY..GEN2_PLAYER_ID_PRIMARY + 2]
            .copy_from_slice(&54321u16.to_be_bytes());
        save[GEN2_PARTY_CRYSTAL] = 1;
        save[GEN2_PARTY_CRYSTAL + 1] = 152;
        save[GEN2_PARTY_CRYSTAL + 2] = 0xFF;
        let names = GEN2_PARTY_CRYSTAL + GEN2_PARTY_NAMES_OFFSET;
        save[names..names + NAME_LEN].copy_from_slice(&enc("CHIKORITA"));

        let meta = parse_save_metadata(&save, Some("POKEMON CRYSTAL"));
        assert_eq!(meta.status, SaveStatus::Loaded);
        assert_eq!(meta.family, Some(GameFamily::Gen2));
        assert_eq!(meta.trainer_name.as_deref(), Some("KRIS"));
        assert_eq!(meta.player_id, Some(54321));
        assert_eq!(meta.party_count(), 1);
        assert_eq!(meta.party[0].display_name(), "CHIKORITA");
    }

    #[test]
    fn rejects_short_or_invalid_data() {
        assert_eq!(
            parse_save_metadata(&[], None),
            SaveMetadata::unavailable(SaveStatus::Missing)
        );
        assert_eq!(
            parse_save_metadata(&[0; 16], None).status,
            SaveStatus::Invalid
        );

        let mut save = vec![0; SAVE_SIZE];
        save[GEN1_PARTY] = 9;
        assert_eq!(
            parse_save_metadata(&save, None).status,
            SaveStatus::Unsupported
        );
    }
}
