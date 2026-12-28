# PP-OCRv4 mobile text recognition model

Reads dimension values and room names in raster drawings.

- Weights: PaddleOCR `ch_PP-OCRv4_rec` (mobile), copyright PaddlePaddle Authors.
- ONNX conversion: RapidOCR.
- License: Apache License 2.0 (`LICENSE` beside this file), as stated by PaddleOCR
  (<https://github.com/PaddlePaddle/PaddleOCR>) and by the model license notice of RapidOCR
  (<https://github.com/RapidAI/RapidOCR>).
- Obtained from: the file `rapidocr_onnxruntime/models/ch_PP-OCRv4_rec_infer.onnx` in the
  `rapidocr_onnxruntime` 1.4.4 wheel on PyPI (wheel SHA-256
  `971d7d5f223a7a808662229df1ef69893809d8457d834e6373d3854bc1782cbf`).
- `model.onnx` SHA-256 `48fc40f24f6d2a207a2b1091d3437eb3cc3eb6b676dc3ef9c37384005483683b`,
  which equals the entry `ch_PP-OCRv4_rec_mobile` in the model registry of RapidOCR 3.10.1
  (`default_models.yaml`).
- `keys.txt` is the character list stored in the model's metadata. It derives from
  PaddleOCR's `ppocr_keys_v1.txt`.
- Modifications: none to the weights.

PaddleOCR does not publish the full list of data the weights were trained on. A buyer's or
a lawyer's review should weigh that before commercial release.
