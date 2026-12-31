# Workflow check reporting

Pure parsing and formatting of GitHub workflow job results. An explicitly empty steps array means nothing ran; missing, null or non-array steps leave execution unknown. The package does not contact GitHub, decide whether a retry or merge is authorized, or validate a repository identity. The application supplies the already validated commit display suffix and independently checks authorization and exact job/attempt identity.

Tests cover missing versus failed results, unknown execution, and report text. Run focused package tests from the workspace root with `python3 -B scripts/blood_cache.py run --scratch-db -- blood test pkg/check-report/check_report.blood`.
