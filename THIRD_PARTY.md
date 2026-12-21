# Third-party components

microdiag uses the Candle inference engine and tokenizer libraries from Hugging Face. The compiled application does not launch a model server or contact an inference provider.

- [Candle](https://github.com/huggingface/candle), MIT or Apache-2.0.
- [Tokenizers](https://github.com/huggingface/tokenizers), Apache-2.0.
- [Qwen3-0.6B](https://huggingface.co/Qwen/Qwen3-0.6B) and its [official Q8 GGUF](https://huggingface.co/Qwen/Qwen3-0.6B-GGUF), Apache-2.0. The model license accompanies the weights in `models/LICENSE-QWEN.txt`.

The build scripts fetch Qwen's files from its ModelScope repositories. `models/manifest.json` pins the model and tokenizer by SHA-256. The runtime verifies both before loading them. Changing files at the download URL causes verification to fail.

`Cargo.lock` records the exact Rust dependency versions. This source package is a local prototype. Before public redistribution, include the full license and notice files for all bundled dependencies.
