use anyhow::{bail, Result};
use std::io::{Read, Seek};
use zip::ZipArchive;

/// Select one ZIP member by candidate basename, in candidate-priority order.
/// More than one path matching the same candidate is ambiguous and rejected
/// instead of making archive ordering decide which package data is loaded.
pub(crate) fn select_index<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    candidates: &[&str],
    label: &str,
) -> Result<Option<usize>> {
    let mut matches = vec![Vec::<(usize, String)>::new(); candidates.len()];
    for index in 0..zip.len() {
        let name = zip.by_index(index)?.name().to_owned();
        let basename = name
            .rsplit(|separator| separator == '/' || separator == '\\')
            .next()
            .unwrap_or(&name);
        if let Some(candidate_index) = candidates
            .iter()
            .position(|candidate| basename.eq_ignore_ascii_case(candidate))
        {
            matches[candidate_index].push((index, name));
        }
    }

    for (candidate, matches) in candidates.iter().zip(matches) {
        match matches.as_slice() {
            [] => {}
            [(index, _)] => return Ok(Some(*index)),
            _ => {
                let paths = matches
                    .iter()
                    .map(|(_, name)| format!("{name:?}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                bail!("{label} is ambiguous: multiple ZIP members match {candidate:?}: {paths}");
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::{write::SimpleFileOptions, ZipWriter};

    fn archive(members: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in members {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn duplicate_case_insensitive_basenames_are_rejected() {
        let bytes = archive(&[("ROM", b"first"), ("nested/rom", b"second")]);
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();

        let error = select_index(&mut zip, &["EngineRom", "rom"], "Engine Rom")
            .unwrap_err()
            .to_string();
        assert!(error.contains("ambiguous"), "{error}");
        assert!(error.contains("ROM"), "{error}");
        assert!(error.contains("nested/rom"), "{error}");
    }

    #[test]
    fn candidates_keep_declared_priority_independent_of_archive_order() {
        let bytes = archive(&[("rom", b"fallback"), ("EngineRom", b"preferred")]);
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();

        let index = select_index(&mut zip, &["EngineRom", "rom"], "Engine Rom")
            .unwrap()
            .unwrap();
        let mut member = zip.by_index(index).unwrap();
        let mut value = Vec::new();
        member.read_to_end(&mut value).unwrap();
        assert_eq!(value, b"preferred");
    }
}
