# Unified diffs

A pure parser and ordered quote formatter for Git unified diffs. No process, filesystem, UI, or other host capabilities are available to the package. The app still acquires diffs, caps displayed rows, handles selections, reviews permissions, and renders the returned data. Pass the `Diff` produced by `read_diff` to `quote_rows`; hand-constructed, invalid file or row ranges are not supported.

Tests cover header-like changed lines, filenames, line numbers, binary markers, and large unordered/sparse selections with duplicate marks. Run focused package tests from the workspace root with `python3 -B scripts/blood_cache.py run --scratch-db -- blood test pkg/diff/diff.blood`.
