# Third-party components

microdiag uses the Candle inference engine and tokenizer libraries from Hugging Face. The compiled application does not launch a model server or contact an inference provider.

- [Candle](https://github.com/huggingface/candle), MIT or Apache-2.0.
- [Tokenizers](https://github.com/huggingface/tokenizers), Apache-2.0.
- [Qwen3-0.6B](https://huggingface.co/Qwen/Qwen3-0.6B) and its [official Q8 GGUF](https://huggingface.co/Qwen/Qwen3-0.6B-GGUF), Apache-2.0. The model license accompanies the weights in `models/LICENSE-QWEN.txt`.

The build scripts fetch Qwen's files from its ModelScope repositories. `models/manifest.json` pins the model and tokenizer by SHA-256. The runtime verifies both before loading them. Changing files at the download URL causes verification to fail.

Both portable packages include the same [notices](notices/) directory. Keep it and the model license with the executable when copying a package.

- [Rust crate notices](notices/crates.txt) lists 162 packages in the combined normal dependency trees for Windows GNU and Linux musl x64. The numbers in the index refer to the license texts below it. Candle's crates share a repository license. The pulp helper uses the license from the matching pulp revision.
- [Rust standard library notices](notices/rust-library.html) cover the Rust runtime and its dependencies. The directory includes the Rust MIT and Apache licenses, LLVM terms, and the GCC Runtime Library Exception with its GPL text.
- The Windows build uses the [MinGW-w64 runtime](notices/COPYING.MinGW-w64-runtime.txt) and [winpthreads](notices/COPYING.winpthreads.txt). The Linux build links [musl](notices/musl.txt) statically.

The application source uses the [MIT license](LICENSE). The model, tokenizer, and third-party components retain their own licenses. Review the notices when changing Cargo.lock, the toolchain, or the bundled model.
