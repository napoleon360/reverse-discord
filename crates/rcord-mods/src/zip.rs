use crate::{
    is_nested_extension, path_issue, ModError, Refusal, ARCHIVE_MAX_BYTES, ENTRIES_MAX,
    PATH_MAX_BYTES, RATIO_FLOOR_BYTES, RATIO_MAX, UNPACKED_MAX_BYTES,
};

#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub name: String,
    pub method: u16,
    pub flags: u16,
    pub crc: u32,
    pub compressed: u32,
    pub size: u32,
    pub offset: u32,
    pub data_start: usize,
    pub directory: bool,
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16, Refusal> {
    bytes
        .get(at..at + 2)
        .map(|slice| u16::from_le_bytes([slice[0], slice[1]]))
        .ok_or_else(|| Refusal::new(ModError::ZipInvalid, "lecture hors de l'archive"))
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, Refusal> {
    bytes
        .get(at..at + 4)
        .map(|slice| u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
        .ok_or_else(|| Refusal::new(ModError::ZipInvalid, "lecture hors de l'archive"))
}

fn truncated(name: &str) -> String {
    name.chars().take(PATH_MAX_BYTES).collect()
}

pub(crate) fn read_entries(bytes: &[u8]) -> Result<Vec<Entry>, Refusal> {
    if bytes.len() > ARCHIVE_MAX_BYTES {
        return Err(Refusal::new(
            ModError::ArchiveSize,
            format!("{} octets", bytes.len()),
        ));
    }
    if bytes.len() < 22 {
        return Err(Refusal::new(ModError::ZipInvalid, "archive trop courte"));
    }
    let end = bytes.len() - 22;
    if u32_at(bytes, end)? != 0x0605_4b50 {
        return Err(Refusal::new(
            ModError::ZipInvalid,
            "fin de répertoire central absente ou suivie de données",
        ));
    }
    let disk = u16_at(bytes, end + 4)?;
    let cd_disk = u16_at(bytes, end + 6)?;
    let on_disk = u16_at(bytes, end + 8)?;
    let total = u16_at(bytes, end + 10)?;
    let cd_size = u32_at(bytes, end + 12)?;
    let cd_offset = u32_at(bytes, end + 16)?;
    let comment = u16_at(bytes, end + 20)?;
    if total == 0xffff || cd_size == 0xffff_ffff || cd_offset == 0xffff_ffff {
        return Err(Refusal::new(ModError::ZipUnsupported, "ZIP64"));
    }
    if disk != 0 || cd_disk != 0 || on_disk != total || comment != 0 {
        return Err(Refusal::new(
            ModError::ZipUnsupported,
            "archive en plusieurs volumes ou commentée",
        ));
    }
    if usize::from(total) > ENTRIES_MAX {
        return Err(Refusal::new(
            ModError::EntryCount,
            format!("{total} entrées"),
        ));
    }
    if total == 0 {
        return Err(Refusal::new(ModError::ManifestMissing, "archive vide"));
    }
    if cd_offset as usize + cd_size as usize != end {
        return Err(Refusal::new(
            ModError::ZipInvalid,
            "répertoire central mal placé",
        ));
    }
    let mut entries: Vec<Entry> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut cursor = cd_offset as usize;
    for _ in 0..total {
        if u32_at(bytes, cursor)? != 0x0201_4b50 {
            return Err(Refusal::new(
                ModError::ZipInvalid,
                "entrée du répertoire central illisible",
            ));
        }
        let made_by = u16_at(bytes, cursor + 4)?;
        let flags = u16_at(bytes, cursor + 8)?;
        let method = u16_at(bytes, cursor + 10)?;
        let crc = u32_at(bytes, cursor + 16)?;
        let compressed = u32_at(bytes, cursor + 20)?;
        let size = u32_at(bytes, cursor + 24)?;
        let name_length = usize::from(u16_at(bytes, cursor + 28)?);
        let extra_length = usize::from(u16_at(bytes, cursor + 30)?);
        let comment_length = usize::from(u16_at(bytes, cursor + 32)?);
        let start_disk = u16_at(bytes, cursor + 34)?;
        let external = u32_at(bytes, cursor + 38)?;
        let offset = u32_at(bytes, cursor + 42)?;
        let name_end = cursor + 46 + name_length;
        if name_end > end {
            return Err(Refusal::new(
                ModError::ZipInvalid,
                "nom d'entrée hors de l'archive",
            ));
        }
        let raw_name = &bytes[cursor + 46..name_end];
        cursor = name_end + extra_length + comment_length;
        if cursor > end {
            return Err(Refusal::new(
                ModError::ZipInvalid,
                "entrée hors du répertoire central",
            ));
        }
        if compressed == 0xffff_ffff
            || size == 0xffff_ffff
            || offset == 0xffff_ffff
            || start_disk != 0
        {
            return Err(Refusal::new(ModError::ZipUnsupported, "ZIP64"));
        }
        if flags & 0x0001 != 0 || flags & 0x0040 != 0 {
            return Err(Refusal::new(ModError::ZipUnsupported, "entrée chiffrée"));
        }
        if flags & 0x0008 != 0 {
            return Err(Refusal::new(
                ModError::ZipUnsupported,
                "descripteur de données",
            ));
        }
        if flags & !0x0806 != 0 {
            return Err(Refusal::new(
                ModError::ZipUnsupported,
                "indicateurs inconnus",
            ));
        }
        if method != 0 && method != 8 {
            return Err(Refusal::new(
                ModError::ZipUnsupported,
                format!("méthode {method}"),
            ));
        }
        let name = std::str::from_utf8(raw_name)
            .map_err(|_| Refusal::new(ModError::PathInvalid, "nom non UTF-8"))?
            .to_owned();
        let directory = name.ends_with('/');
        let path = if directory {
            name[..name.len() - 1].to_owned()
        } else {
            name.clone()
        };
        if path_issue(&path) {
            return Err(Refusal::new(ModError::PathInvalid, truncated(&name)));
        }
        let host = made_by >> 8;
        let kind = (external >> 16) & 0xf000;
        if host == 3 && kind == 0xa000 {
            return Err(Refusal::new(ModError::Symlink, path));
        }
        if host == 3 && kind != 0 && kind != 0x8000 && kind != 0x4000 {
            return Err(Refusal::new(ModError::Symlink, path));
        }
        if directory && (size != 0 || compressed > 2) {
            return Err(Refusal::new(
                ModError::ZipInvalid,
                format!("dossier {path} avec un contenu"),
            ));
        }
        let key = name.to_lowercase();
        if names.contains(&key) {
            return Err(Refusal::new(ModError::DuplicateEntry, path));
        }
        names.push(key);
        if !directory && is_nested_extension(&path) {
            return Err(Refusal::new(ModError::NestedArchive, path));
        }
        entries.push(Entry {
            name: path,
            method,
            flags,
            crc,
            compressed,
            size,
            offset,
            data_start: 0,
            directory,
        });
    }
    if cursor != end {
        return Err(Refusal::new(
            ModError::ZipInvalid,
            "répertoire central de taille incohérente",
        ));
    }
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by_key(|index| entries[*index].offset);
    let mut expected = 0usize;
    for index in order {
        let entry = &mut entries[index];
        let offset = entry.offset as usize;
        if offset != expected {
            return Err(Refusal::new(
                ModError::ZipInvalid,
                "données hors des entrées déclarées",
            ));
        }
        if u32_at(bytes, offset)? != 0x0403_4b50 {
            return Err(Refusal::new(
                ModError::ZipInvalid,
                "en-tête local illisible",
            ));
        }
        let flags = u16_at(bytes, offset + 6)?;
        let method = u16_at(bytes, offset + 8)?;
        let crc = u32_at(bytes, offset + 14)?;
        let compressed = u32_at(bytes, offset + 18)?;
        let size = u32_at(bytes, offset + 22)?;
        let name_length = usize::from(u16_at(bytes, offset + 26)?);
        let extra_length = usize::from(u16_at(bytes, offset + 28)?);
        let local_name = bytes
            .get(offset + 30..offset + 30 + name_length)
            .unwrap_or(&[]);
        let central_name = if entry.directory {
            format!("{}/", entry.name)
        } else {
            entry.name.clone()
        };
        if flags != entry.flags
            || method != entry.method
            || crc != entry.crc
            || compressed != entry.compressed
            || size != entry.size
            || local_name != central_name.as_bytes()
        {
            return Err(Refusal::new(
                ModError::ZipInvalid,
                format!(
                    "en-tête local de {} différent du répertoire central",
                    entry.name
                ),
            ));
        }
        entry.data_start = offset + 30 + name_length + extra_length;
        expected = entry.data_start + entry.compressed as usize;
        if expected > cd_offset as usize {
            return Err(Refusal::new(
                ModError::ZipInvalid,
                format!("{} déborde sur le répertoire central", entry.name),
            ));
        }
    }
    if expected != cd_offset as usize {
        return Err(Refusal::new(
            ModError::ZipInvalid,
            "données hors des entrées déclarées",
        ));
    }
    let mut unpacked = 0u64;
    let mut packed = 0u64;
    for entry in &entries {
        if entry.method == 0 && entry.compressed != entry.size {
            return Err(Refusal::new(
                ModError::ZipInvalid,
                format!("{} : taille stockée incohérente", entry.name),
            ));
        }
        if entry.size as usize > UNPACKED_MAX_BYTES {
            return Err(Refusal::new(ModError::UnpackedSize, entry.name.clone()));
        }
        if entry.size as u64 > RATIO_FLOOR_BYTES
            && entry.size as u64 > entry.compressed as u64 * RATIO_MAX
        {
            return Err(Refusal::new(ModError::Ratio, entry.name.clone()));
        }
        unpacked += u64::from(entry.size);
        packed += u64::from(entry.compressed);
    }
    if unpacked > UNPACKED_MAX_BYTES as u64 {
        return Err(Refusal::new(
            ModError::UnpackedSize,
            format!("{unpacked} octets"),
        ));
    }
    if unpacked > RATIO_FLOOR_BYTES && unpacked > packed * RATIO_MAX {
        return Err(Refusal::new(ModError::Ratio, "archive entière"));
    }
    Ok(entries)
}

pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                0xedb8_8320 ^ (crc >> 1)
            } else {
                crc >> 1
            };
        }
    }
    crc ^ 0xffff_ffff
}

fn inflate_strict(raw: &[u8], size: usize) -> Result<Vec<u8>, Refusal> {
    use miniz_oxide::inflate::core::{decompress, inflate_flags, DecompressorOxide};
    use miniz_oxide::inflate::TINFLStatus;
    let mut out = vec![0u8; size + 1];
    let mut state = Box::<DecompressorOxide>::default();
    let (status, consumed, written) = decompress(
        &mut state,
        raw,
        &mut out,
        0,
        inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF,
    );
    if status != TINFLStatus::Done {
        return Err(Refusal::new(
            ModError::ZipInvalid,
            "flux deflate illisible ou plus grand que déclaré",
        ));
    }
    if consumed != raw.len() {
        return Err(Refusal::new(
            ModError::ZipInvalid,
            "données après la fin du flux deflate",
        ));
    }
    if written != size {
        return Err(Refusal::new(
            ModError::ZipInvalid,
            "contenu de taille différente de la taille déclarée",
        ));
    }
    out.truncate(size);
    Ok(out)
}

pub(crate) fn content_of(bytes: &[u8], entry: &Entry) -> Result<Vec<u8>, Refusal> {
    let raw = bytes
        .get(entry.data_start..entry.data_start + entry.compressed as usize)
        .ok_or_else(|| Refusal::new(ModError::ZipInvalid, "contenu hors de l'archive"))?;
    let data = if entry.method == 0 {
        raw.to_vec()
    } else {
        inflate_strict(raw, entry.size as usize)?
    };
    if data.len() != entry.size as usize || crc32(&data) != entry.crc {
        return Err(Refusal::new(
            ModError::ZipInvalid,
            format!("{} : contenu altéré", entry.name),
        ));
    }
    Ok(data)
}
