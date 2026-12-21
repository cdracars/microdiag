# Validation

Validated on December 21, 2026, on Windows x64 and Ubuntu 22.04 under WSL.

The Windows release build succeeds with the GNU Rust toolchain. `cargo fmt --check` passes. Clippy passes with warnings treated as errors. All seven software tests pass, including command-input validation, command argument boundaries, output limits, UTF-16 decoding, process timeouts, VM-check scope, and the memory follow-up rule.

Windows collection succeeded for system details, memory, processes, disk, WSL state, and Hyper-V metrics. Windows-to-WSL collection succeeded for system details, memory, processes, and disk. A missing SSH service returned its nonzero status in the report. The CLI preserved an existing report file and rejected a model with an incorrect checksum.

The packaged Windows executable loaded its adjacent model files from a different working directory. A live RAM request collected memory and processes. A packaged DNS request ran successfully through WSL, with `decision_source` set to `dns_probe`.

The final Windows and Linux model-and-playbook evaluations each matched 10 of 11 fixtures. The remaining mismatch selected an extra memory check after a process-list request was already answered. The test expected `finish`. This limitation remains visible in `eval/result-windows.json` and `eval/result-linux.json`; it is not counted as a pass. The two deterministic playbooks are identified separately from model choices.

The static Linux release builds successfully. The packaged Linux executable collected system details, memory, processes, and disk information in WSL with zero command failures. ELF inspection found no dynamic interpreter. Its default model directory passed verification. Both packaged executables match their respective build outputs by SHA-256.

The Windows evaluation took 22.41 seconds with two inference threads on this machine. Its measured peak working set was 2,120,732,672 bytes, about 2 GiB. These measurements are specific to this run and hardware.

The GGUF model and tokenizer are pinned by SHA-256 and verified before loading. The executable embeds Candle and uses the original Qwen3-0.6B Q8 weights. The weights have not been fine-tuned. Specialization is in the prompt, constrained name decoder, catalog, and Rust playbooks.

Generated assessments are disabled by default. An earlier prototype assessment made unsupported claims. The default report retains command evidence and does not claim a verified root cause.
