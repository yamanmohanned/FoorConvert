# Release checklist

## Owner decisions and credentials

- [ ] Legal entity, support contact, governing law
- [ ] Lawyer review of privacy policy and terms
- [ ] Prices and evaluation length
- [ ] License signing key generated offline; public key set as
      `FLOORCONVERT_LICENSE_PUBLIC_KEY` for release builds
- [ ] Code signing certificate; signing step added and the signed artifact verified
- [ ] Payment provider and merchant account
- [ ] Repository visibility reviewed (source of a proprietary product)
- [ ] Authorization to publish

## Engineering

- [ ] CI green on the release commit (Linux and Windows jobs)
- [ ] `python scripts/third_party.py --check`; license audit reviewed
- [ ] `cargo audit`, `pnpm audit --prod` clean
- [ ] Holdout benchmark recorded for this candidate; real-plan benchmark recorded
- [ ] Beta checklist complete
- [ ] Version updated in `Cargo.toml`, `tauri.conf.json`, `package.json`
- [ ] Release notes and known limitations current
- [ ] Installer checksum published with the installer
