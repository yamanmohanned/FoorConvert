# Dataset and model registry

## In use

| Name | Kind | Origin | License | Commercial use |
| --- | --- | --- | --- | --- |
| Synthetic floor plans | Generated at test time | `ml/synthetic-generator/generate.py` | Own work (VELQOR) | Yes |
| PP-OCRv4 mobile text recognition | Model weights, shipped | [`assets/models/ppocr-v4-rec`](../assets/models/ppocr-v4-rec/NOTICE.md) (PaddleOCR; ONNX conversion by RapidOCR) | Apache-2.0 | Yes, with attribution. Training data not fully published; see the notice |

Rendering uses DejaVu fonts when present (permissive license). No datasets are stored in
the repository. The model file is committed (10.9 MB); its SHA-256 is checked by a test.

## Not used

Checked on 2026-12-28. Nothing below was downloaded, trained on or shipped.

| Name | Reason | Source of the terms |
| --- | --- | --- |
| CubiCasa5K | CC BY-NC-SA 4.0: non-commercial, share-alike | Record <https://zenodo.org/records/2613548> (license field) |
| FloorPlanCAD | CC BY-NC 4.0: non-commercial; the authors state they do not own the drawings' copyrights | <https://floorplancad.github.io> (from search results; recheck before any use) |
| Structured3D | Non-commercial research and education; no redistribution | Terms as reproduced on a dataset mirror (from search results; recheck before any use) |
| RPLAN | No license text found, so treated as not permitted | Search only |
