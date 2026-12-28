use super::*;

/// Parse a page range string like "1-3, 5, 7-9" into unique 1-based page numbers.
pub fn parse_page_ranges(expr: &str, max_pages: u32) -> Result<Vec<u32>> {
    if max_pages == 0 {
        bail!("PDF has no pages");
    }
    const LIMIT: u32 = 4_000_000;
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        if max_pages > LIMIT {
            bail!("Page selection exceeds four million entries");
        }
        return Ok((1..=max_pages).collect());
    }

    let mut pages = Vec::new();
    // Limit both output allocation and work from overlapping ranges.
    let mut remaining = LIMIT;
    let mut seen = HashSet::new();

    for part in trimmed.split(',') {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        if let Some((start_s, end_s)) = token.split_once('-') {
            let start: u32 = start_s
                .trim()
                .parse()
                .with_context(|| format!("Invalid start page in '{}'", token))?;
            let end: u32 = end_s
                .trim()
                .parse()
                .with_context(|| format!("Invalid end page in '{}'", token))?;
            if start == 0 || end == 0 || start > end || end > max_pages {
                bail!(
                    "Page range '{}' is out of bounds (1..={})",
                    token,
                    max_pages
                );
            }
            remaining = remaining
                .checked_sub(end - start + 1)
                .context("Page selection exceeds four million entries including duplicates")?;
            for p in start..=end {
                if seen.insert(p) {
                    pages.push(p);
                }
            }
        } else {
            let p: u32 = token
                .parse()
                .with_context(|| format!("Invalid page number '{}'", token))?;
            if p == 0 || p > max_pages {
                bail!("Page {} is out of bounds (1..={})", p, max_pages);
            }
            remaining = remaining
                .checked_sub(1)
                .context("Page selection exceeds four million entries including duplicates")?;
            if seen.insert(p) {
                pages.push(p);
            }
        }
    }

    if pages.is_empty() {
        bail!("No valid pages specified");
    }
    Ok(pages)
}

/// Validate page range expression for Remove Pages (rejects blank and all-pages removal).
pub fn validate_remove_ranges(expr: &str, max_pages: u32) -> Result<Vec<u32>> {
    if expr.trim().is_empty() {
        bail!("Specify page numbers or ranges to remove (e.g. 1, 3-5).");
    }
    let pages = parse_page_ranges(expr, max_pages)?;
    if pages.len() >= max_pages as usize {
        bail!("Cannot remove all pages from the PDF.");
    }
    Ok(pages)
}

/// Validate page range expression for Extract Pages (rejects blank expression).
pub fn validate_extract_ranges(expr: &str, max_pages: u32) -> Result<Vec<u32>> {
    if expr.trim().is_empty() {
        bail!("Specify page numbers or ranges to extract (e.g. 1-3, 5).");
    }
    parse_page_ranges(expr, max_pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_implicit_and_explicit_expansion() {
        assert!(parse_page_ranges("", u32::MAX).is_err());
        assert!(parse_page_ranges("1-4294967295", u32::MAX).is_err());
        assert!(parse_page_ranges("1,1-4000000", u32::MAX).is_err());
        assert_eq!(
            parse_page_ranges("4294967295,1", u32::MAX).unwrap(),
            [u32::MAX, 1]
        );
    }
}
