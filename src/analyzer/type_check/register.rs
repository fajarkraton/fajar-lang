//! Builtin registration and symbol table initialization for the type checker.
//!
//! Contains `register_builtins()` (OS/ML/HAL function signatures) and
//! `register_item()` (first-pass declaration registration).

use crate::parser::ast::*;

use super::*;

impl TypeChecker {
    pub(super) fn register_builtins(&mut self) {
        let builtins = vec![
            (
                "print",
                Type::Function {
                    params: vec![Type::Unknown],
                    ret: Box::new(Type::Void),
                },
            ),
            (
                "println",
                Type::Function {
                    params: vec![Type::Unknown],
                    ret: Box::new(Type::Void),
                },
            ),
            (
                "len",
                Type::Function {
                    params: vec![Type::Unknown],
                    ret: Box::new(Type::I64),
                },
            ),
            (
                "type_of",
                Type::Function {
                    params: vec![Type::Unknown],
                    ret: Box::new(Type::Str),
                },
            ),
            (
                "const_type_name",
                Type::Function {
                    params: vec![Type::Unknown],
                    ret: Box::new(Type::Str),
                },
            ),
            (
                "const_field_names",
                Type::Function {
                    params: vec![Type::Unknown],
                    ret: Box::new(Type::Unknown),
                },
            ),
            (
                "to_string",
                Type::Function {
                    params: vec![Type::Unknown],
                    ret: Box::new(Type::Str),
                },
            ),
            (
                "to_int",
                Type::Function {
                    params: vec![Type::Unknown],
                    ret: Box::new(Type::I64),
                },
            ),
            (
                "to_float",
                Type::Function {
                    params: vec![Type::Unknown],
                    ret: Box::new(Type::F64),
                },
            ),
            (
                "format",
                Type::Function {
                    params: vec![Type::Unknown],
                    ret: Box::new(Type::Str),
                },
            ),
            (
                "assert",
                Type::Function {
                    params: vec![Type::Bool],
                    ret: Box::new(Type::Void),
                },
            ),
            (
                "assert_eq",
                Type::Function {
                    params: vec![Type::Unknown, Type::Unknown],
                    ret: Box::new(Type::Void),
                },
            ),
            (
                "push",
                Type::Function {
                    params: vec![Type::Unknown, Type::Unknown],
                    ret: Box::new(Type::Unknown),
                },
            ),
            (
                "pop",
                Type::Function {
                    params: vec![Type::Unknown],
                    ret: Box::new(Type::Unknown),
                },
            ),
        ];

        for (name, ty) in builtins {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty,
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // OS runtime builtins (all return Unknown for now — proper typing later)
        let os_fns: Vec<(&str, Vec<Type>, Type)> = vec![
            ("mem_alloc", vec![Type::I64, Type::I64], Type::Unknown),
            ("mem_free", vec![Type::Unknown], Type::Void),
            ("mem_read_u8", vec![Type::Unknown], Type::I64),
            ("mem_read_u32", vec![Type::Unknown], Type::I64),
            ("mem_read_u64", vec![Type::Unknown], Type::I64),
            ("mem_write_u8", vec![Type::Unknown, Type::I64], Type::Void),
            ("mem_write_u32", vec![Type::Unknown, Type::I64], Type::Void),
            ("mem_write_u64", vec![Type::Unknown, Type::I64], Type::Void),
            (
                "page_map",
                vec![Type::Unknown, Type::Unknown, Type::I64],
                Type::Void,
            ),
            ("page_unmap", vec![Type::Unknown], Type::Void),
            ("irq_register", vec![Type::I64, Type::Str], Type::Void),
            ("irq_unregister", vec![Type::I64], Type::Void),
            ("irq_enable", vec![], Type::Void),
            ("irq_disable", vec![], Type::Void),
            ("port_read", vec![Type::I64], Type::I64),
            ("port_write", vec![Type::I64, Type::I64], Type::Void),
            (
                "syscall_define",
                vec![Type::I64, Type::Str, Type::I64],
                Type::Void,
            ),
            ("syscall_dispatch", vec![Type::Unknown], Type::Str),
            // GPIO builtins (v2.0 Q6A)
            ("gpio_open", vec![Type::I64], Type::I64),
            ("gpio_close", vec![Type::I64], Type::Void),
            ("gpio_set_direction", vec![Type::I64, Type::Str], Type::Void),
            ("gpio_write", vec![Type::I64, Type::I64], Type::Void),
            ("gpio_read", vec![Type::I64], Type::I64),
            ("gpio_toggle", vec![Type::I64], Type::Void),
            // UART builtins (v2.0 Q6A)
            ("uart_open", vec![Type::I64, Type::I64], Type::I64),
            ("uart_close", vec![Type::I64], Type::Void),
            ("uart_write_byte", vec![Type::I64, Type::I64], Type::Void),
            ("uart_read_byte", vec![Type::I64], Type::I64),
            ("uart_write_str", vec![Type::I64, Type::Str], Type::Void),
            // PWM builtins (v2.0 Q6A)
            ("pwm_open", vec![Type::I64], Type::I64),
            ("pwm_close", vec![Type::I64], Type::Void),
            ("pwm_set_frequency", vec![Type::I64, Type::I64], Type::Void),
            ("pwm_set_duty", vec![Type::I64, Type::I64], Type::Void),
            ("pwm_enable", vec![Type::I64], Type::Void),
            ("pwm_disable", vec![Type::I64], Type::Void),
            // SPI builtins (v2.0 Q6A)
            ("spi_open", vec![Type::I64, Type::I64], Type::I64),
            ("spi_close", vec![Type::I64], Type::Void),
            ("spi_transfer", vec![Type::I64, Type::I64], Type::I64),
            ("spi_write", vec![Type::I64, Type::Str], Type::Void),
            // NPU builtins (v2.0 Q6A)
            ("npu_available", vec![], Type::Bool),
            ("npu_info", vec![], Type::Str),
            ("npu_load", vec![Type::Str], Type::I64),
            ("npu_infer", vec![Type::I64, Type::I64], Type::I64),
            (
                "qnn_quantize",
                vec![
                    Type::Tensor {
                        element: Box::new(Type::F64),
                        dims: vec![],
                    },
                    Type::Str,
                ],
                Type::I64,
            ),
            (
                "qnn_dequantize",
                vec![Type::I64],
                Type::Tensor {
                    element: Box::new(Type::F64),
                    dims: vec![],
                },
            ),
            ("qnn_version", vec![], Type::Str),
            // Timing builtins (v2.0)
            ("delay_ms", vec![Type::I64], Type::Void),
            ("delay_us", vec![Type::I64], Type::Void),
            // GPU/OpenCL builtins — detection (v2.0 Q6A)
            ("gpu_available", vec![], Type::Bool),
            ("gpu_info", vec![], Type::Str),
            // Edge AI / production builtins (v2.0 Q6A)
            ("cpu_temp", vec![], Type::I64),
            ("cpu_freq", vec![], Type::I64),
            ("mem_usage", vec![], Type::I64),
            ("sys_uptime", vec![], Type::I64),
            ("log_to_file", vec![Type::Str, Type::Str], Type::Bool),
            // Watchdog / deployment builtins (v2.0 Q6A)
            ("watchdog_start", vec![Type::I64], Type::I64),
            ("watchdog_kick", vec![Type::I64], Type::Bool),
            ("watchdog_stop", vec![Type::I64], Type::Bool),
            ("process_id", vec![], Type::I64),
            ("sleep_ms", vec![Type::I64], Type::Void),
            // Cache / file utilities (v2.0 Q6A)
            ("cache_set", vec![Type::Str, Type::Str], Type::Bool),
            ("cache_get", vec![Type::Str], Type::Str),
            ("cache_clear", vec![], Type::Void),
            // HTTP server (TQ12.1)
            ("http_listen", vec![Type::I64, Type::I64], Type::I64),
            ("file_size", vec![Type::Str], Type::I64),
            (
                "dir_list",
                vec![Type::Str],
                Type::Array(Box::new(Type::Str)),
            ),
            ("env_var", vec![Type::Str], Type::Str),
            // x86_64 port I/O builtins (FajarOS Nova)
            ("port_outb", vec![Type::I64, Type::I64], Type::I64),
            ("port_inb", vec![Type::I64], Type::I64),
            ("port_read_u8", vec![Type::I64], Type::I64),
            ("port_read_u32", vec![Type::I64], Type::I64),
            ("port_write_u32", vec![Type::I64, Type::I64], Type::Void),
            // Kernel print builtins (VGA output)
            ("cprint", vec![Type::Str, Type::I64], Type::Void),
            ("cprintln", vec![Type::Str, Type::I64], Type::Void),
            ("cprint_decimal", vec![Type::I64, Type::I64], Type::Void),
            // CPU halt
            ("__halt", vec![], Type::Void),
            // ARM64 builtins
            (
                "eret_to_el0",
                vec![Type::I64, Type::I64, Type::I64],
                Type::Void,
            ),
            ("gic_ack", vec![], Type::I64),
            ("gic_cpu_init", vec![Type::Unknown], Type::Void),
            ("gic_eoi", vec![Type::I64], Type::Void),
            (
                "mmu_enable",
                vec![Type::I64, Type::I64, Type::I64],
                Type::Void,
            ),
            ("read_el", vec![], Type::I64),
            ("read_midr", vec![], Type::I64),
            ("timer_freq", vec![], Type::I64),
            ("timer_set", vec![Type::I64], Type::Void),
            ("pit_get_ticks", vec![], Type::I64),
            // Kernel internals used by extension files
            ("frame_alloc_pages", vec![Type::I64], Type::I64),
            ("frame_free_pages", vec![Type::I64, Type::I64], Type::Void),
            ("frame_count_used", vec![], Type::I64),
            (
                "ext2_inode_get_block",
                vec![Type::I64, Type::I64],
                Type::I64,
            ),
            ("nvme_read_block", vec![Type::Unknown], Type::I64),
            ("nvme_write_block", vec![Type::Unknown], Type::I64),
            // Database builtins (TQ12.2 SQLite via rusqlite)
            ("db_open", vec![Type::Unknown], Type::I64),
            ("db_execute", vec![Type::Unknown], Type::I64),
            ("db_query", vec![Type::Unknown], Type::Unknown),
            // TQ12.2 closure (2026-05-08): register the 4 builtins that
            // were dispatched in interpreter but missing from analyzer
            // name table. Per docs/archive/TQ12_2_SQLITE_B0_FINDINGS.md.
            ("db_close", vec![Type::I64], Type::Void),
            ("db_begin", vec![Type::I64], Type::Void),
            ("db_commit", vec![Type::I64], Type::Void),
            ("db_rollback", vec![Type::I64], Type::Void),
            // CQ1.4 closure (2026-05-09): expose 7 crypto fns to .fj
            // source (RSA + ed25519 + sha256). All byte-array I/O is
            // hex-encoded as `str` per docs/archive/CQ1_4_RSA_B0_FINDINGS.md §3
            // Option B. Closes the systemic gap where 30 crypto.rs fns
            // were unreachable from .fj source. Slow keygen (~1-3s) is
            // accepted trade-off for a usable signing capability.
            (
                "rsa_generate_2048",
                vec![],
                Type::Tuple(vec![Type::Str, Type::Str]),
            ),
            ("rsa_sign", vec![Type::Str, Type::Str], Type::Str),
            (
                "rsa_verify",
                vec![Type::Str, Type::Str, Type::Str],
                Type::Bool,
            ),
            (
                "ed25519_generate",
                vec![],
                Type::Tuple(vec![Type::Str, Type::Str]),
            ),
            ("ed25519_sign", vec![Type::Str, Type::Str], Type::Str),
            (
                "ed25519_verify",
                vec![Type::Str, Type::Str, Type::Str],
                Type::Bool,
            ),
            ("sha256", vec![Type::Str], Type::Str),
            // v35.3.0 Batch 1 (2026-05-09): trivial wrappers per
            // docs/archive/V35_3_0_FULL_CRYPTO_B0_FINDINGS.md §2.
            ("sha384", vec![Type::Str], Type::Str),
            ("sha512", vec![Type::Str], Type::Str),
            ("hex_encode_str", vec![Type::Str], Type::Str),
            ("hex_decode_str", vec![Type::Str], Type::Str),
            ("base64_encode_str", vec![Type::Str], Type::Str),
            ("base64_decode_str", vec![Type::Str], Type::Str),
            ("constant_time_eq", vec![Type::Str, Type::Str], Type::Bool),
            ("random_u64_range", vec![Type::I64, Type::I64], Type::I64),
            ("argon2_hash", vec![Type::Str], Type::Str),
            ("argon2_verify", vec![Type::Str, Type::Str], Type::Bool),
            // v35.3.0 Batch 2 (2026-05-09): MAC + KDF + RNG bytes.
            // Hex-encoded byte I/O for key/salt/ikm/tag inputs.
            ("hmac_sha256", vec![Type::Str, Type::Str], Type::Str),
            (
                "hmac_sha256_verify",
                vec![Type::Str, Type::Str, Type::Str],
                Type::Bool,
            ),
            (
                "pbkdf2_sha256",
                vec![Type::Str, Type::Str, Type::I64, Type::I64],
                Type::Str,
            ),
            (
                "hkdf_sha256",
                vec![Type::Str, Type::Str, Type::Str, Type::I64],
                Type::Str,
            ),
            ("random_bytes", vec![Type::I64], Type::Str),
            // v35.3.0 Batch 3 (2026-05-09): AES-128/256 GCM + CBC.
            // GCM encrypt returns Tuple(ciphertext_hex, tag_hex);
            // GCM decrypt returns plaintext_hex or empty on auth fail.
            // CBC encrypt returns ciphertext_hex; CBC decrypt returns
            // plaintext_hex or empty on padding fail. All byte I/O hex.
            (
                "aes128_gcm_encrypt",
                vec![Type::Str, Type::Str, Type::Str, Type::Str],
                Type::Tuple(vec![Type::Str, Type::Str]),
            ),
            (
                "aes128_gcm_decrypt",
                vec![Type::Str, Type::Str, Type::Str, Type::Str, Type::Str],
                Type::Str,
            ),
            (
                "aes256_gcm_encrypt",
                vec![Type::Str, Type::Str, Type::Str, Type::Str],
                Type::Tuple(vec![Type::Str, Type::Str]),
            ),
            (
                "aes256_gcm_decrypt",
                vec![Type::Str, Type::Str, Type::Str, Type::Str, Type::Str],
                Type::Str,
            ),
            (
                "aes128_cbc_encrypt",
                vec![Type::Str, Type::Str, Type::Str],
                Type::Str,
            ),
            (
                "aes128_cbc_decrypt",
                vec![Type::Str, Type::Str, Type::Str],
                Type::Str,
            ),
            (
                "aes256_cbc_encrypt",
                vec![Type::Str, Type::Str, Type::Str],
                Type::Str,
            ),
            (
                "aes256_cbc_decrypt",
                vec![Type::Str, Type::Str, Type::Str],
                Type::Str,
            ),
            // v35.3.0 Batch 4 (2026-05-09): X25519 key exchange.
            // Returns (pub_hex, secret_hex) tuple. v35.3.1 (2026-05-09)
            // adds x25519_dh for shared-secret derivation; also fixed
            // x25519_generate impl from broken Ed25519-proxy → real
            // X25519 via x25519-dalek (BREAKING for v35.3.0 keys).
            // Per docs/archive/V35_3_1_X25519_DH_B0_FINDINGS.md.
            (
                "x25519_generate",
                vec![],
                Type::Tuple(vec![Type::Str, Type::Str]),
            ),
            ("x25519_dh", vec![Type::Str, Type::Str], Type::Str),
            ("x86_serial_init", vec![Type::I64, Type::I64], Type::I64),
            ("set_uart_mode_x86", vec![Type::I64], Type::Void),
            // x86_64 CPUID + SSE builtins
            ("cpuid_eax", vec![Type::I64], Type::I64),
            ("cpuid_ebx", vec![Type::I64], Type::I64),
            ("cpuid_ecx", vec![Type::I64], Type::I64),
            ("cpuid_edx", vec![Type::I64], Type::I64),
            ("sse_enable", vec![], Type::Void),
            ("read_cr0", vec![], Type::I64),
            ("read_cr3", vec![], Type::I64),
            ("write_cr3", vec![Type::I64], Type::Void),
            ("read_cr2", vec![], Type::I64),
            ("read_cr4", vec![], Type::I64),
            // x86_64 IDT + PIC + PIT builtins (Phase 3)
            ("idt_init", vec![], Type::Void),
            ("pic_remap", vec![], Type::Void),
            ("pic_eoi", vec![Type::I64], Type::Void),
            ("pit_init", vec![Type::I64], Type::Void),
            ("read_timer_ticks", vec![], Type::I64),
            // String byte access — accept both str and i64 (pointer) for no_std compat
            ("str_byte_at", vec![Type::Unknown, Type::I64], Type::I64),
            ("str_len", vec![Type::Unknown], Type::I64),
            // Process scheduler builtins (Phase 4)
            ("proc_table_addr", vec![], Type::I64),
            ("get_current_pid", vec![], Type::I64),
            ("set_current_pid", vec![Type::I64], Type::Void),
            ("get_proc_count", vec![], Type::I64),
            ("proc_create", vec![Type::I64], Type::I64),
            ("yield_proc", vec![], Type::Void),
            // Phase 5: Ring 3 + SYSCALL
            ("tss_init", vec![], Type::Void),
            ("syscall_init", vec![], Type::Void),
            ("proc_create_user", vec![Type::I64], Type::I64),
            // Phase 6: Keyboard + PCI
            ("kb_read_scancode", vec![], Type::I64),
            ("kb_has_data", vec![], Type::I64),
            (
                "pci_read32",
                vec![Type::I64, Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            (
                "pci_write32",
                vec![Type::I64, Type::I64, Type::I64, Type::I64, Type::I64],
                Type::Void,
            ),
            // Volatile read/write (all widths)
            ("volatile_read", vec![Type::I64], Type::I64),
            ("volatile_write", vec![Type::I64, Type::I64], Type::Void),
            ("volatile_read_u8", vec![Type::I64], Type::I64),
            ("volatile_write_u8", vec![Type::I64, Type::I64], Type::Void),
            ("volatile_read_u16", vec![Type::I64], Type::I64),
            ("volatile_write_u16", vec![Type::I64, Type::I64], Type::Void),
            ("volatile_read_u32", vec![Type::I64], Type::I64),
            ("volatile_write_u32", vec![Type::I64, Type::I64], Type::Void),
            ("volatile_read_u64", vec![Type::I64], Type::I64),
            ("volatile_write_u64", vec![Type::I64, Type::I64], Type::Void),
            // Phase 5 (Gap G-A): SMP-correct atomic ops with SeqCst ordering.
            // atomic_cas returns previous value at *addr (caller checks
            // prev == expected for success). atomic_fetch_add returns prev.
            ("atomic_load_u64", vec![Type::I64], Type::I64),
            ("atomic_store_u64", vec![Type::I64, Type::I64], Type::Void),
            (
                "atomic_cas_u64",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            (
                "atomic_fetch_add_u64",
                vec![Type::I64, Type::I64],
                Type::I64,
            ),
            // Memory fence
            ("memory_fence", vec![], Type::Void),
            // Function address intrinsic (returns address of named function)
            ("fn_addr", vec![Type::Str], Type::I64),
            // Signal handlers
            (
                "signal_set_handler",
                vec![Type::I64, Type::I64, Type::I64],
                Type::Void,
            ),
            ("signal_get_handler", vec![Type::I64, Type::I64], Type::I64),
            // RamFS helpers
            ("ramfs_name_len", vec![Type::I64], Type::I64),
            // Buffer read/write helpers (LE + BE)
            ("buffer_read_u16_le", vec![Type::I64], Type::I64),
            ("buffer_read_u32_le", vec![Type::I64], Type::I64),
            ("buffer_read_u64_le", vec![Type::I64], Type::I64),
            (
                "buffer_write_u16_le",
                vec![Type::I64, Type::I64],
                Type::Void,
            ),
            (
                "buffer_write_u32_le",
                vec![Type::I64, Type::I64],
                Type::Void,
            ),
            (
                "buffer_write_u64_le",
                vec![Type::I64, Type::I64],
                Type::Void,
            ),
            ("buffer_read_u16_be", vec![Type::I64], Type::I64),
            ("buffer_read_u32_be", vec![Type::I64], Type::I64),
            ("buffer_read_u64_be", vec![Type::I64], Type::I64),
            (
                "buffer_write_u16_be",
                vec![Type::I64, Type::I64],
                Type::Void,
            ),
            (
                "buffer_write_u32_be",
                vec![Type::I64, Type::I64],
                Type::Void,
            ),
            (
                "buffer_write_u64_be",
                vec![Type::I64, Type::I64],
                Type::Void,
            ),
            // Phase 8: ACPI + SMP
            ("acpi_shutdown", vec![], Type::Void),
            ("acpi_find_rsdp", vec![], Type::I64),
            ("acpi_get_cpu_count", vec![Type::I64], Type::I64),
            ("rdtsc", vec![], Type::I64),
            // Phase 5+8: MSR, CR3, CR2, CR4, INVLPG
            ("read_msr", vec![Type::I64], Type::I64),
            ("write_msr", vec![Type::I64, Type::I64], Type::I64),
            ("read_cr3", vec![], Type::I64),
            ("write_cr3", vec![Type::I64], Type::Void),
            ("read_cr2", vec![], Type::I64),
            ("read_cr4", vec![], Type::I64),
            ("write_cr4", vec![Type::I64], Type::Void),
            ("invlpg", vec![Type::I64], Type::Void),
            // Phase 5: FPU, Ring 3, SMP
            ("fxsave", vec![Type::I64], Type::Void),
            ("fxrstor", vec![Type::I64], Type::Void),
            (
                "iretq_to_user",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            ("rdrand", vec![], Type::I64),
            // FajarOS Nova v0.2: system builtins
            ("hlt", vec![], Type::Void),
            ("cli", vec![], Type::Void),
            ("sti", vec![], Type::Void),
            ("cpuid", vec![Type::I64, Type::I64], Type::I64),
            ("rdmsr", vec![Type::I64], Type::I64),
            ("wrmsr", vec![Type::I64, Type::I64], Type::I64),
            // FajarOS Nova v0.3 Stage A: Extended Port I/O
            ("port_inw", vec![Type::I64], Type::I64),
            ("port_ind", vec![Type::I64], Type::I64),
            ("port_outw", vec![Type::I64, Type::I64], Type::Void),
            ("port_outd", vec![Type::I64, Type::I64], Type::Void),
            // FajarOS Nova v0.3 Stage A: CPU Control
            ("ltr", vec![Type::I64], Type::Void),
            ("lgdt_mem", vec![Type::I64], Type::Void),
            ("lidt_mem", vec![Type::I64], Type::Void),
            ("swapgs", vec![], Type::Void),
            ("int_n", vec![Type::I64], Type::Void),
            ("pause", vec![], Type::Void),
            ("stac", vec![], Type::Void),
            ("clac", vec![], Type::Void),
            // FajarOS Nova v0.3 Stage A: Buffer Operations
            (
                "memcmp_buf",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            (
                "memcpy_buf",
                vec![Type::I64, Type::I64, Type::I64],
                Type::Void,
            ),
            (
                "memset_buf",
                vec![Type::I64, Type::I64, Type::I64],
                Type::Void,
            ),
            // Phase 3 bare-metal HAL builtins (v3.0 FajarOS)
            // GPIO
            (
                "gpio_config",
                vec![Type::I64, Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            ("gpio_set_output", vec![Type::I64], Type::I64),
            ("gpio_set_input", vec![Type::I64], Type::I64),
            ("gpio_set_pull", vec![Type::I64, Type::I64], Type::I64),
            ("gpio_set_irq", vec![Type::I64, Type::I64], Type::I64),
            // UART
            ("uart_init", vec![Type::I64, Type::I64], Type::I64),
            ("uart_available", vec![Type::I64], Type::I64),
            // SPI
            ("spi_init", vec![Type::I64, Type::I64], Type::I64),
            (
                "spi_cs_set",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            // I2C
            ("i2c_init", vec![Type::I64, Type::I64], Type::I64),
            // Timer
            ("timer_get_ticks", vec![], Type::I64),
            ("timer_get_freq", vec![], Type::I64),
            ("timer_set_deadline", vec![Type::I64], Type::Void),
            ("timer_enable_virtual", vec![], Type::Void),
            ("timer_disable_virtual", vec![], Type::Void),
            ("sleep_us", vec![Type::I64], Type::Void),
            ("time_since_boot", vec![], Type::I64),
            ("timer_mark_boot", vec![], Type::Void),
            // DMA
            ("dma_alloc", vec![Type::I64], Type::I64),
            ("dma_free", vec![Type::I64, Type::I64], Type::Void),
            (
                "dma_config",
                vec![Type::I64, Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            ("dma_start", vec![Type::I64], Type::I64),
            ("dma_wait", vec![Type::I64], Type::I64),
            ("dma_status", vec![Type::I64], Type::I64),
            ("dma_barrier", vec![], Type::Void),
            // Phase 4: Storage builtins (v3.0 FajarOS)
            ("nvme_init", vec![], Type::I64),
            (
                "nvme_read",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            (
                "nvme_write",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            ("sd_init", vec![], Type::I64),
            ("sd_read_block", vec![Type::I64, Type::I64], Type::I64),
            ("sd_write_block", vec![Type::I64, Type::I64], Type::I64),
            ("vfs_mount", vec![Type::Str, Type::I64], Type::I64),
            ("vfs_open", vec![Type::Str, Type::I64], Type::I64),
            ("vfs_read", vec![Type::I64, Type::I64, Type::I64], Type::I64),
            (
                "vfs_write",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            ("vfs_close", vec![Type::I64], Type::I64),
            ("vfs_stat", vec![Type::Str], Type::I64),
            // Phase 5: Network builtins (v3.0 FajarOS)
            ("eth_init", vec![], Type::I64),
            ("net_socket", vec![Type::I64], Type::I64),
            ("net_bind", vec![Type::I64, Type::I64], Type::I64),
            ("net_listen", vec![Type::I64], Type::I64),
            ("net_accept", vec![Type::I64], Type::I64),
            (
                "net_connect",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            ("net_send", vec![Type::I64, Type::I64, Type::I64], Type::I64),
            ("net_recv", vec![Type::I64, Type::I64, Type::I64], Type::I64),
            ("net_close", vec![Type::I64], Type::I64),
            // Phase 6: Display & Input (v3.0 FajarOS)
            ("fb_init", vec![Type::I64, Type::I64], Type::I64),
            (
                "fb_write_pixel",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            (
                "fb_fill_rect",
                vec![Type::I64, Type::I64, Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            ("fb_width", vec![], Type::I64),
            ("fb_height", vec![], Type::I64),
            // V27.5 P1.4: VESA framebuffer extensions
            ("fb_set_base", vec![Type::I64], Type::I64),
            ("fb_scroll", vec![Type::I64], Type::I64),
            ("kb_init", vec![], Type::I64),
            ("kb_read", vec![], Type::I64),
            ("kb_available", vec![], Type::I64),
            // Phase 8: OS Services (v3.0 FajarOS)
            ("proc_spawn", vec![Type::I64], Type::I64),
            ("proc_wait", vec![Type::I64], Type::I64),
            ("proc_kill", vec![Type::I64], Type::I64),
            ("proc_self", vec![], Type::I64),
            ("proc_yield", vec![], Type::Void),
            ("sys_poweroff", vec![], Type::Void),
            ("sys_reboot", vec![], Type::Void),
            ("sys_cpu_temp", vec![], Type::I64),
            ("sys_ram_total", vec![], Type::I64),
            ("sys_ram_free", vec![], Type::I64),
            // V27.5 P4.2: Capability type builtins (Cap<T> linear type)
            ("cap_new", vec![Type::I64], Type::I64),
            ("cap_unwrap", vec![Type::I64], Type::I64),
            ("cap_is_valid", vec![Type::I64], Type::I64),
            // V27.5 P1.2: AI scheduler builtins
            (
                "tensor_workload_hint",
                vec![Type::I64, Type::I64],
                Type::I64,
            ),
            (
                "schedule_ai_task",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            // Context switch builtins
            ("sched_get_saved_sp", vec![], Type::I64),
            ("sched_set_next_sp", vec![Type::I64], Type::Void),
            ("sched_read_proc", vec![Type::I64], Type::I64),
            ("sched_write_proc", vec![Type::I64, Type::I64], Type::Void),
            // Syscall builtins
            ("syscall_arg0", vec![], Type::I64),
            ("syscall_arg1", vec![], Type::I64),
            ("syscall_arg2", vec![], Type::I64),
            ("syscall_set_return", vec![Type::I64], Type::Void),
            ("svc", vec![Type::I64, Type::I64, Type::I64], Type::I64),
            ("switch_ttbr0", vec![Type::I64], Type::Void),
            ("read_ttbr0", vec![], Type::I64),
            ("tlbi_va", vec![Type::I64], Type::Void),
            // User-mode runtime (for @safe services)
            ("user_print", vec![Type::I64, Type::I64], Type::I64),
            ("user_print_i64", vec![Type::I64], Type::Void),
            ("user_println", vec![], Type::Void),
            ("user_exit", vec![Type::I64], Type::Void),
            ("user_getpid", vec![], Type::I64),
            ("user_yield", vec![], Type::Void),
            ("user_read", vec![Type::I64, Type::I64], Type::I64),
            ("ipc_send", vec![Type::I64, Type::I64], Type::I64),
            ("ipc_recv", vec![Type::I64, Type::I64], Type::I64),
            ("ipc_call", vec![Type::I64, Type::I64, Type::I64], Type::I64),
            ("ipc_reply", vec![Type::I64, Type::I64], Type::I64),
            // Async IPC (E9)
            ("ipc_try_recv", vec![Type::I64, Type::I64], Type::I64),
            ("ipc_notify", vec![Type::I64, Type::I64], Type::I64),
            (
                "ipc_select",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            (
                "user_mmap",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            // WebSocket builtins
            ("ws_connect", vec![Type::Str], Type::I64),
            ("ws_send", vec![Type::I64, Type::Str], Type::I64),
            ("ws_recv", vec![Type::I64], Type::Unknown),
            ("ws_close", vec![Type::I64], Type::Void),
            // MQTT builtins
            ("mqtt_connect", vec![Type::Str], Type::I64),
            (
                "mqtt_publish",
                vec![Type::I64, Type::Str, Type::Str],
                Type::Void,
            ),
            ("mqtt_subscribe", vec![Type::I64, Type::Str], Type::Void),
            ("mqtt_recv", vec![Type::I64], Type::Unknown),
            ("mqtt_disconnect", vec![Type::I64], Type::Void),
            // GUI builtins
            (
                "gui_window",
                vec![Type::Str, Type::I64, Type::I64],
                Type::Void,
            ),
            (
                "gui_label",
                vec![Type::Str, Type::I64, Type::I64],
                Type::Void,
            ),
            (
                "gui_button",
                vec![
                    Type::Str,
                    Type::I64,
                    Type::I64,
                    Type::I64,
                    Type::I64,
                    Type::Str,
                ],
                Type::Void,
            ),
            (
                "gui_rect",
                vec![Type::I64, Type::I64, Type::I64, Type::I64, Type::I64],
                Type::Void,
            ),
            (
                "gui_layout",
                vec![Type::Str, Type::I64, Type::I64],
                Type::Void,
            ),
            // Regex builtins
            ("regex_match", vec![Type::Str, Type::Str], Type::Bool),
            ("regex_find", vec![Type::Str, Type::Str], Type::Unknown),
            ("regex_find_all", vec![Type::Str, Type::Str], Type::Unknown),
            (
                "regex_replace",
                vec![Type::Str, Type::Str, Type::Str],
                Type::Str,
            ),
            (
                "regex_replace_all",
                vec![Type::Str, Type::Str, Type::Str],
                Type::Str,
            ),
            ("regex_captures", vec![Type::Str, Type::Str], Type::Unknown),
            // BLE builtins
            ("ble_scan", vec![], Type::Unknown),
            ("ble_connect", vec![Type::Str], Type::I64),
            ("ble_read", vec![Type::I64, Type::Str], Type::Unknown),
            (
                "ble_write",
                vec![Type::I64, Type::Str, Type::Unknown],
                Type::Bool,
            ),
            ("ble_disconnect", vec![Type::I64], Type::Void),
            // Async builtins (V10) — return Future<T>
            (
                "async_sleep",
                vec![Type::I64],
                Type::Future {
                    inner: Box::new(Type::Void),
                },
            ),
            (
                "async_http_get",
                vec![Type::Str],
                Type::Future {
                    inner: Box::new(Type::Str),
                },
            ),
            (
                "async_http_post",
                vec![Type::Str, Type::Str],
                Type::Future {
                    inner: Box::new(Type::Str),
                },
            ),
            (
                "async_spawn",
                vec![Type::Str],
                Type::Future {
                    inner: Box::new(Type::Unknown),
                },
            ),
            ("async_join", vec![Type::Unknown], Type::Unknown),
            ("async_select", vec![Type::Unknown], Type::Unknown),
            ("async_timeout", vec![Type::I64, Type::Str], Type::Unknown),
            // HTTP framework builtins (V10 P3)
            ("http_server", vec![Type::I64], Type::I64),
            (
                "http_route",
                vec![Type::I64, Type::Str, Type::Str, Type::Str],
                Type::Void,
            ),
            ("http_middleware", vec![Type::I64, Type::Str], Type::Void),
            ("http_start", vec![Type::I64, Type::I64], Type::I64),
            (
                "http_start_tls",
                vec![Type::I64, Type::I64, Type::Str, Type::Str],
                Type::I64,
            ),
            ("request_json", vec![Type::Str], Type::Unknown),
            ("response_json", vec![Type::I64, Type::Str], Type::Str),
        ];
        for (name, params, ret) in os_fns {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // ML runtime builtins (tensor operations)
        // Dynamic tensor type: Tensor<f64>[] — unknown shape, compatible with all tensors
        let dyn_t = Type::dynamic_tensor();
        let ml_fns: Vec<(&str, Vec<Type>, Type)> = vec![
            // Creation functions → return dynamic tensor
            ("tensor_zeros", vec![Type::Unknown], dyn_t.clone()),
            ("tensor_ones", vec![Type::Unknown], dyn_t.clone()),
            ("tensor_randn", vec![Type::Unknown], dyn_t.clone()),
            ("zeros", vec![Type::Unknown], dyn_t.clone()),
            ("ones", vec![Type::Unknown], dyn_t.clone()),
            ("randn", vec![Type::Unknown], dyn_t.clone()),
            ("tensor_rand", vec![Type::Unknown], dyn_t.clone()),
            ("tensor_eye", vec![Type::I64], dyn_t.clone()),
            ("eye", vec![Type::I64], dyn_t.clone()),
            ("tensor_full", vec![Type::Unknown, Type::F64], dyn_t.clone()),
            (
                "tensor_from_data",
                vec![Type::Unknown, Type::Unknown],
                dyn_t.clone(),
            ),
            ("from_data", vec![Type::Unknown], dyn_t.clone()),
            // Shape query
            ("tensor_shape", vec![dyn_t.clone()], Type::Unknown), // returns array
            ("shape", vec![dyn_t.clone()], Type::Unknown),
            (
                "tensor_reshape",
                vec![dyn_t.clone(), Type::Unknown],
                dyn_t.clone(),
            ),
            ("reshape", vec![dyn_t.clone(), Type::Unknown], dyn_t.clone()),
            ("tensor_numel", vec![dyn_t.clone()], Type::I64),
            // Tensor arithmetic → return dynamic tensor
            (
                "tensor_add",
                vec![dyn_t.clone(), dyn_t.clone()],
                dyn_t.clone(),
            ),
            (
                "tensor_sub",
                vec![dyn_t.clone(), dyn_t.clone()],
                dyn_t.clone(),
            ),
            (
                "tensor_mul",
                vec![dyn_t.clone(), dyn_t.clone()],
                dyn_t.clone(),
            ),
            (
                "tensor_div",
                vec![dyn_t.clone(), dyn_t.clone()],
                dyn_t.clone(),
            ),
            ("tensor_neg", vec![dyn_t.clone()], dyn_t.clone()),
            (
                "tensor_matmul",
                vec![dyn_t.clone(), dyn_t.clone()],
                dyn_t.clone(),
            ),
            ("matmul", vec![dyn_t.clone(), dyn_t.clone()], dyn_t.clone()),
            ("tensor_transpose", vec![dyn_t.clone()], dyn_t.clone()),
            ("transpose", vec![dyn_t.clone()], dyn_t.clone()),
            ("tensor_sum", vec![dyn_t.clone()], dyn_t.clone()),
            ("tensor_mean", vec![dyn_t.clone()], dyn_t.clone()),
            // Activation functions → return dynamic tensor (same shape as input)
            ("tensor_relu", vec![dyn_t.clone()], dyn_t.clone()),
            ("relu", vec![dyn_t.clone()], dyn_t.clone()),
            ("tensor_sigmoid", vec![dyn_t.clone()], dyn_t.clone()),
            ("sigmoid", vec![dyn_t.clone()], dyn_t.clone()),
            ("tensor_tanh", vec![dyn_t.clone()], dyn_t.clone()),
            ("tensor_softmax", vec![dyn_t.clone()], dyn_t.clone()),
            ("softmax", vec![dyn_t.clone()], dyn_t.clone()),
            ("tensor_gelu", vec![dyn_t.clone()], dyn_t.clone()),
            (
                "tensor_leaky_relu",
                vec![dyn_t.clone(), Type::F64],
                dyn_t.clone(),
            ),
            // V20.5 Tier 4: New tensor/scalar operations
            ("sign", vec![dyn_t.clone()], dyn_t.clone()),
            ("argmin", vec![dyn_t.clone()], Type::I64),
            ("norm", vec![dyn_t.clone()], Type::F64),
            ("dot", vec![dyn_t.clone(), dyn_t.clone()], Type::F64),
            ("exp_tensor", vec![dyn_t.clone()], dyn_t.clone()),
            ("log_tensor", vec![dyn_t.clone()], dyn_t.clone()),
            ("sqrt_tensor", vec![dyn_t.clone()], dyn_t.clone()),
            ("abs_tensor", vec![dyn_t.clone()], dyn_t.clone()),
            ("exp", vec![Type::F64], Type::F64),
            ("gamma", vec![Type::F64], Type::F64),
            // ── Integer wrapping arithmetic (FAJARQUANT_RUST_TO_FJ_PLAN
            // Phase 3.B / R4 LCG seed reproducibility — port of Rust's
            // u64::wrapping_mul/add/sub. Operands and result are i64;
            // wrap is mod 2^64 since fj-lang i64 is 64-bit. Surfaced
            // by lcg_next_f64 port; see commit chain in
            // docs/FAJARQUANT_FJ_PORT_PHASE_3_FINDINGS.md.
            ("wrapping_mul", vec![Type::I64, Type::I64], Type::I64),
            ("wrapping_add", vec![Type::I64, Type::I64], Type::I64),
            ("wrapping_sub", vec![Type::I64, Type::I64], Type::I64),
            ("saturating_mul", vec![Type::I64, Type::I64], Type::I64),
            ("saturating_add", vec![Type::I64, Type::I64], Type::I64),
            ("saturating_sub", vec![Type::I64, Type::I64], Type::I64),
            (
                "clamp_tensor",
                vec![dyn_t.clone(), Type::F64, Type::F64],
                dyn_t.clone(),
            ),
            (
                "where_tensor",
                vec![dyn_t.clone(), dyn_t.clone(), dyn_t.clone()],
                dyn_t.clone(),
            ),
            // FajarQuant Phase 1: TurboQuant
            (
                "turboquant_create",
                vec![Type::I64, Type::I64],
                Type::Unknown,
            ),
            (
                "turboquant_encode",
                vec![Type::Unknown, dyn_t.clone()],
                Type::Unknown,
            ),
            (
                "turboquant_decode",
                vec![Type::Unknown, Type::Unknown],
                dyn_t.clone(),
            ),
            (
                "turboquant_inner_product",
                vec![Type::Unknown, dyn_t.clone(), dyn_t.clone()],
                Type::Unknown,
            ),
            // FajarQuant Phase 2: Adaptive
            (
                "fajarquant_compare",
                vec![Type::I64, Type::I64, Type::I64],
                Type::Unknown,
            ),
            // FajarQuant × CUDA: GPU codebook dot product
            (
                "gpu_fq_codebook_dot",
                vec![
                    dyn_t.clone(),
                    dyn_t.clone(),
                    dyn_t.clone(),
                    Type::I64,
                    Type::I64,
                ],
                dyn_t.clone(),
            ),
            // FajarQuant Phase 3: Fused attention
            (
                "fq_kv_cache_create",
                vec![Type::I64, Type::I64],
                Type::Unknown,
            ),
            (
                "fq_kv_cache_append",
                vec![Type::I64, Type::I64, dyn_t.clone(), dyn_t.clone()],
                Type::Unknown,
            ),
            (
                "fq_fused_attention",
                vec![
                    dyn_t.clone(),
                    dyn_t.clone(),
                    dyn_t.clone(),
                    Type::I64,
                    Type::I64,
                ],
                dyn_t.clone(),
            ),
            // FajarQuant Phase 4: Hierarchical
            (
                "fq_schedule_create",
                vec![Type::I64, Type::I64, Type::F64],
                Type::Unknown,
            ),
            (
                "fq_hierarchical_stats",
                vec![Type::I64, Type::I64, Type::I64, Type::F64, Type::I64],
                Type::Unknown,
            ),
            // AVX2/AES-NI (LLVM-only — interpreter returns clear error)
            (
                "avx2_dot_f32",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            (
                "avx2_add_f32",
                vec![Type::I64, Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            (
                "avx2_mul_f32",
                vec![Type::I64, Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            (
                "avx2_relu_f32",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            // AVX2 i64 integer SIMD (for kernel fixed-point vecmat)
            (
                "avx2_dot_i64",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            (
                "avx2_add_i64",
                vec![Type::I64, Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            (
                "avx2_mul_i64",
                vec![Type::I64, Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            (
                "aesni_encrypt_block",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            (
                "aesni_decrypt_block",
                vec![Type::I64, Type::I64, Type::I64],
                Type::I64,
            ),
            // String free functions
            ("split", vec![Type::Str, Type::Str], Type::Unknown),
            ("trim", vec![Type::Str], Type::Str),
            ("contains", vec![Type::Str, Type::Str], Type::Bool),
            ("starts_with", vec![Type::Str, Type::Str], Type::Bool),
            ("ends_with", vec![Type::Str, Type::Str], Type::Bool),
            ("replace", vec![Type::Str, Type::Str, Type::Str], Type::Str),
            ("read_file_text", vec![Type::Str], Type::Str),
            // GPU discovery
            ("gpu_discover", vec![], Type::Unknown),
            // Loss functions → return dynamic tensor
            (
                "tensor_mse_loss",
                vec![dyn_t.clone(), dyn_t.clone()],
                dyn_t.clone(),
            ),
            (
                "mse_loss",
                vec![dyn_t.clone(), dyn_t.clone()],
                dyn_t.clone(),
            ),
            (
                "tensor_cross_entropy",
                vec![dyn_t.clone(), dyn_t.clone()],
                dyn_t.clone(),
            ),
            (
                "tensor_bce_loss",
                vec![dyn_t.clone(), dyn_t.clone()],
                dyn_t.clone(),
            ),
            // Shape manipulation → return dynamic tensor
            ("tensor_flatten", vec![dyn_t.clone()], dyn_t.clone()),
            ("flatten", vec![dyn_t.clone()], dyn_t.clone()),
            (
                "tensor_squeeze",
                vec![dyn_t.clone(), Type::I64],
                dyn_t.clone(),
            ),
            (
                "tensor_unsqueeze",
                vec![dyn_t.clone(), Type::I64],
                dyn_t.clone(),
            ),
            // Reductions → return dynamic tensor
            ("tensor_max", vec![dyn_t.clone()], dyn_t.clone()),
            ("tensor_min", vec![dyn_t.clone()], dyn_t.clone()),
            ("tensor_argmax", vec![dyn_t.clone()], Type::I64),
            // Creation
            (
                "tensor_arange",
                vec![Type::F64, Type::F64, Type::F64],
                dyn_t.clone(),
            ),
            (
                "tensor_linspace",
                vec![Type::F64, Type::F64, Type::I64],
                dyn_t.clone(),
            ),
            ("tensor_xavier", vec![Type::I64, Type::I64], dyn_t.clone()),
            // Loss
            (
                "tensor_l1_loss",
                vec![dyn_t.clone(), dyn_t.clone()],
                dyn_t.clone(),
            ),
            // Memory management (no-op in interpreter, meaningful in native codegen)
            ("tensor_free", vec![dyn_t.clone()], Type::Void),
            // Shape query → return scalar integers
            ("tensor_rows", vec![dyn_t.clone()], Type::I64),
            ("tensor_cols", vec![dyn_t.clone()], Type::I64),
            // Element access
            ("tensor_row", vec![dyn_t.clone(), Type::I64], dyn_t.clone()),
            (
                "tensor_set",
                vec![dyn_t.clone(), Type::I64, Type::I64, Type::I64],
                Type::Void,
            ),
            // Normalization and scaling
            ("tensor_normalize", vec![dyn_t.clone()], dyn_t.clone()),
            (
                "tensor_scale",
                vec![dyn_t.clone(), Type::I64],
                dyn_t.clone(),
            ),
            // GPU/OpenCL tensor builtins — CPU fallback (v2.0 Q6A)
            (
                "gpu_matmul",
                vec![dyn_t.clone(), dyn_t.clone()],
                dyn_t.clone(),
            ),
            ("gpu_add", vec![dyn_t.clone(), dyn_t.clone()], dyn_t.clone()),
            ("gpu_relu", vec![dyn_t.clone()], dyn_t.clone()),
            ("gpu_sigmoid", vec![dyn_t.clone()], dyn_t.clone()),
            ("gpu_mul", vec![dyn_t.clone(), dyn_t.clone()], dyn_t.clone()),
            ("gpu_transpose", vec![dyn_t.clone()], dyn_t.clone()),
            ("gpu_sum", vec![dyn_t.clone()], Type::F64),
            // Short aliases for common tensor ops (match interpreter builtins)
            ("matmul", vec![dyn_t.clone(), dyn_t.clone()], dyn_t.clone()),
            ("relu", vec![dyn_t.clone()], dyn_t.clone()),
            ("sigmoid", vec![dyn_t.clone()], dyn_t.clone()),
            ("tanh", vec![dyn_t.clone()], dyn_t.clone()),
            ("softmax", vec![dyn_t.clone()], dyn_t.clone()),
            ("gelu", vec![dyn_t.clone()], dyn_t.clone()),
            ("leaky_relu", vec![dyn_t.clone()], dyn_t.clone()),
            ("argmax", vec![dyn_t.clone()], Type::I64),
            ("from_data", vec![Type::Unknown], dyn_t.clone()),
            ("transpose", vec![dyn_t.clone()], dyn_t.clone()),
            ("reshape", vec![dyn_t.clone(), Type::Unknown], dyn_t.clone()),
            ("flatten", vec![dyn_t.clone()], dyn_t.clone()),
            ("eye", vec![Type::I64], dyn_t.clone()),
            ("xavier", vec![Type::I64, Type::I64], dyn_t.clone()),
            ("backward", vec![dyn_t.clone()], Type::Void),
            ("grad", vec![dyn_t.clone()], dyn_t.clone()),
            ("requires_grad", vec![dyn_t.clone()], Type::Void),
            (
                "mse_loss",
                vec![dyn_t.clone(), dyn_t.clone()],
                dyn_t.clone(),
            ),
            (
                "cross_entropy_loss",
                vec![dyn_t.clone(), dyn_t.clone()],
                dyn_t.clone(),
            ),
            (
                "cross_entropy",
                vec![dyn_t.clone(), dyn_t.clone()],
                dyn_t.clone(),
            ),
            (
                "concat",
                vec![dyn_t.clone(), dyn_t.clone(), Type::I64],
                dyn_t.clone(),
            ),
            ("accuracy", vec![Type::Unknown, Type::Unknown], Type::F64),
        ];
        for (name, params, ret) in ml_fns {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // Built-in enum constructors (Some, None, Ok, Err, Ready, Pending)
        let enum_constructors: Vec<(&str, Type)> = vec![
            (
                "Some",
                Type::Function {
                    params: vec![Type::Unknown],
                    ret: Box::new(Type::Unknown),
                },
            ),
            ("None", Type::Unknown),
            (
                "Ok",
                Type::Function {
                    params: vec![Type::Unknown],
                    ret: Box::new(Type::Unknown),
                },
            ),
            (
                "Err",
                Type::Function {
                    params: vec![Type::Unknown],
                    ret: Box::new(Type::Unknown),
                },
            ),
            (
                "Ready",
                Type::Function {
                    params: vec![Type::Unknown],
                    ret: Box::new(Type::Enum {
                        name: "Poll".to_string(),
                    }),
                },
            ),
            (
                "Pending",
                Type::Enum {
                    name: "Poll".to_string(),
                },
            ),
        ];
        for (name, ty) in enum_constructors {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty,
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // Built-in constants (PI, E)
        self.symbols.define(Symbol {
            name: "PI".to_string(),
            ty: Type::F64,
            mutable: false,
            span: Span::new(0, 0),
            used: false,
        });
        self.symbols.define(Symbol {
            name: "E".to_string(),
            ty: Type::F64,
            mutable: false,
            span: Span::new(0, 0),
            used: false,
        });

        // Error/debug builtins
        let debug_fns: Vec<(&str, Vec<Type>, Type)> = vec![
            ("panic", vec![Type::Unknown], Type::Never),
            ("todo", vec![], Type::Never),
            ("dbg", vec![Type::Unknown], Type::Unknown),
            ("eprint", vec![Type::Unknown], Type::Void),
            ("eprintln", vec![Type::Unknown], Type::Void),
            // AA2: Async ecosystem builtins
            ("join", vec![Type::Unknown], Type::Unknown),
            ("timeout", vec![Type::Unknown, Type::Unknown], Type::Unknown),
            ("spawn", vec![Type::Unknown], Type::Unknown),
        ];
        for (name, params, ret) in debug_fns {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // Math builtins (accept Unknown to allow both int and float args)
        let math_fns: Vec<(&str, Vec<Type>, Type)> = vec![
            ("abs", vec![Type::Unknown], Type::Unknown),
            ("sqrt", vec![Type::Unknown], Type::F64),
            ("pow", vec![Type::Unknown, Type::Unknown], Type::F64),
            ("log", vec![Type::Unknown], Type::F64),
            ("log2", vec![Type::Unknown], Type::F64),
            ("log10", vec![Type::Unknown], Type::F64),
            ("sin", vec![Type::Unknown], Type::F64),
            ("cos", vec![Type::Unknown], Type::F64),
            ("tan", vec![Type::Unknown], Type::F64),
            ("floor", vec![Type::Unknown], Type::F64),
            ("ceil", vec![Type::Unknown], Type::F64),
            ("round", vec![Type::Unknown], Type::F64),
            (
                "clamp",
                vec![Type::Unknown, Type::Unknown, Type::Unknown],
                Type::Unknown,
            ),
            ("min", vec![Type::Unknown, Type::Unknown], Type::Unknown),
            ("max", vec![Type::Unknown, Type::Unknown], Type::Unknown),
        ];
        for (name, params, ret) in math_fns {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // Collection builtins (HashMap)
        let collection_fns: Vec<(&str, Vec<Type>, Type)> = vec![
            ("map_new", vec![], Type::Unknown),
            (
                "map_insert",
                vec![Type::Unknown, Type::Str, Type::Unknown],
                Type::Unknown,
            ),
            ("map_get", vec![Type::Unknown, Type::Str], Type::Unknown),
            (
                "map_get_or",
                vec![Type::Unknown, Type::Str, Type::Unknown],
                Type::Unknown,
            ),
            ("map_remove", vec![Type::Unknown, Type::Str], Type::Unknown),
            (
                "map_contains_key",
                vec![Type::Unknown, Type::Str],
                Type::Bool,
            ),
            ("map_keys", vec![Type::Unknown], Type::Unknown),
            ("map_values", vec![Type::Unknown], Type::Unknown),
            ("map_len", vec![Type::Unknown], Type::I64),
        ];
        for (name, params, ret) in collection_fns {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // V18: Networking builtins
        let net_fns: Vec<(&str, Vec<Type>, Type)> = vec![
            ("http_get", vec![Type::Str], Type::Unknown),
            ("http_post", vec![Type::Str, Type::Str], Type::Unknown),
            ("tcp_connect", vec![Type::Str], Type::Unknown),
            ("tcp_send", vec![Type::I64, Type::Str], Type::Unknown),
            ("tcp_recv", vec![Type::I64], Type::Unknown),
            ("tcp_close", vec![Type::I64], Type::Unknown),
            ("dns_resolve", vec![Type::Str], Type::Unknown),
            // V18: FFI builtins
            ("ffi_load_library", vec![Type::Str], Type::Unknown),
            (
                "ffi_register",
                vec![Type::I64, Type::Str, Type::Str, Type::I64],
                Type::Unknown,
            ),
            ("ffi_call", vec![Type::Unknown], Type::Unknown),
            // V18: ML layers
            // V18: Channels
            ("channel_create", vec![], Type::I64),
            ("channel_send", vec![Type::I64, Type::Unknown], Type::Bool),
            ("channel_recv", vec![Type::I64], Type::Unknown),
            // V18: ML layers
            (
                "MultiHeadAttention",
                vec![Type::I64, Type::I64],
                Type::Unknown,
            ),
            ("attention", vec![Type::I64, Type::I64], Type::Unknown),
        ];
        for (name, params, ret) in net_fns {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // File I/O builtins
        let io_fns: Vec<(&str, Vec<Type>, Type)> = vec![
            ("read_file", vec![Type::Str], Type::Unknown),
            ("write_file", vec![Type::Str, Type::Str], Type::Unknown),
            ("append_file", vec![Type::Str, Type::Str], Type::Unknown),
            // Self-host Stage 2 helper: shell out to a command, return exit code (i64).
            // Stdout/stderr inherit parent. -1 if launch failed.
            ("run_command", vec![Type::Str], Type::I64),
            ("read_binary", vec![Type::Str], Type::Unknown),
            (
                "write_binary",
                vec![Type::Str, Type::Unknown],
                Type::Unknown,
            ),
            // MNIST builtins
            (
                "mnist_load_images",
                vec![Type::Str, Type::I64],
                Type::Unknown,
            ),
            (
                "mnist_load_labels",
                vec![Type::Str, Type::I64],
                Type::Unknown,
            ),
            // GPU builtins
            ("thread_idx", vec![Type::I64], Type::I64),
            ("block_idx", vec![], Type::I64),
            ("block_dim", vec![Type::I64], Type::I64),
            ("grid_dim", vec![], Type::I64),
            ("gpu_sync", vec![], Type::Void),
            ("file_exists", vec![Type::Str], Type::Bool),
        ];
        for (name, params, ret) in io_fns {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // Metrics builtins
        let metrics_fns: Vec<(&str, Vec<Type>, Type)> = vec![
            (
                "metric_accuracy",
                vec![Type::Unknown, Type::Unknown],
                Type::F64,
            ),
            (
                "metric_precision",
                vec![Type::Unknown, Type::Unknown, Type::I64],
                Type::F64,
            ),
            (
                "metric_recall",
                vec![Type::Unknown, Type::Unknown, Type::I64],
                Type::F64,
            ),
            (
                "metric_f1_score",
                vec![Type::Unknown, Type::Unknown, Type::I64],
                Type::F64,
            ),
        ];
        for (name, params, ret) in metrics_fns {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // Autograd builtins
        let autograd_fns: Vec<(&str, Vec<Type>, Type)> = vec![
            ("tensor_backward", vec![dyn_t.clone()], Type::Void),
            ("backward", vec![dyn_t.clone()], Type::Void),
            ("tensor_grad", vec![dyn_t.clone()], dyn_t.clone()),
            ("grad", vec![dyn_t.clone()], dyn_t.clone()),
            ("tensor_requires_grad", vec![dyn_t.clone()], Type::Bool),
            (
                "tensor_set_requires_grad",
                vec![dyn_t.clone(), Type::Bool],
                dyn_t.clone(),
            ),
            (
                "set_requires_grad",
                vec![dyn_t.clone(), Type::Bool],
                dyn_t.clone(),
            ),
            ("tensor_detach", vec![dyn_t.clone()], dyn_t.clone()),
            ("tensor_clear_tape", vec![], Type::Void),
            ("tensor_no_grad_begin", vec![], Type::Void),
            ("tensor_no_grad_end", vec![], Type::Void),
        ];
        for (name, params, ret) in autograd_fns {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // Optimizer builtins
        let optim_fns: Vec<(&str, Vec<Type>, Type)> = vec![
            (
                "optimizer_sgd",
                vec![Type::Unknown, Type::Unknown],
                Type::Unknown,
            ),
            ("SGD", vec![Type::Unknown, Type::Unknown], Type::Unknown),
            ("optimizer_adam", vec![Type::F64], Type::Unknown),
            ("Adam", vec![Type::F64], Type::Unknown),
            (
                "optimizer_step",
                vec![Type::Unknown, Type::Unknown],
                dyn_t.clone(),
            ),
            (
                "optim_step",
                vec![Type::Unknown, Type::Unknown],
                dyn_t.clone(),
            ),
            ("optimizer_zero_grad", vec![Type::Unknown], dyn_t.clone()),
            ("zero_grad", vec![Type::Unknown], dyn_t.clone()),
        ];
        for (name, params, ret) in optim_fns {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // Model export builtins (variadic: path, name1, tensor1, ...)
        let export_fns: Vec<(&str, Vec<Type>, Type)> = vec![
            ("model_save", vec![Type::Unknown], Type::Unknown),
            ("model_save_quantized", vec![Type::Unknown], Type::Unknown),
        ];
        for (name, params, ret) in export_fns {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // Quantization builtins
        self.symbols.define(Symbol {
            name: "quantize_int8".to_string(),
            ty: Type::Function {
                params: vec![dyn_t.clone()],
                ret: Box::new(dyn_t.clone()),
            },
            mutable: false,
            span: Span::new(0, 0),
            used: false,
        });
        // B5.L1: Multi-bit quantization builtins
        let quantized_t = Type::Quantized {
            element: Box::new(Type::F64),
            bits: 0, // 0 = any bit width (polymorphic)
        };
        let quant_builtins: Vec<(&str, Vec<Type>, Type)> = vec![
            (
                "quantize",
                vec![dyn_t.clone(), Type::I64],
                quantized_t.clone(),
            ),
            ("dequantize", vec![quantized_t.clone()], dyn_t.clone()),
            ("quantized_bits", vec![quantized_t.clone()], Type::I64),
            (
                "quantized_shape",
                vec![quantized_t.clone()],
                Type::Array(Box::new(Type::I64)),
            ),
            ("quantized_scale", vec![quantized_t.clone()], Type::F64),
            ("quantized_numel", vec![quantized_t.clone()], Type::I64),
            ("quantized_size_bytes", vec![quantized_t], Type::I64),
        ];
        for (name, params, ret) in quant_builtins {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // B5.L2: Hadamard transform builtins
        let hadamard_builtins: Vec<(&str, Vec<Type>, Type)> = vec![
            ("hadamard", vec![dyn_t.clone()], dyn_t.clone()),
            ("hadamard_inverse", vec![dyn_t.clone()], dyn_t.clone()),
            (
                "hadamard_quantize",
                vec![dyn_t.clone(), Type::I64],
                Type::Quantized {
                    element: Box::new(Type::F64),
                    bits: 0,
                },
            ),
            (
                "matmul_quantized",
                vec![
                    dyn_t.clone(),
                    Type::Quantized {
                        element: Box::new(Type::F64),
                        bits: 0,
                    },
                ],
                dyn_t.clone(),
            ),
        ];
        for (name, params, ret) in hadamard_builtins {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // B5.L7: KV cache builtins
        // v3 Phase A: per-axis stats + quant modes
        let v3_builtins: Vec<(&str, Vec<Type>, Type)> = vec![
            ("var_axis", vec![dyn_t.clone(), Type::I64], dyn_t.clone()),
            ("std_axis", vec![dyn_t.clone(), Type::I64], dyn_t.clone()),
            (
                "kurtosis_axis",
                vec![dyn_t.clone(), Type::I64],
                dyn_t.clone(),
            ),
            (
                "skewness_axis",
                vec![dyn_t.clone(), Type::I64],
                dyn_t.clone(),
            ),
            (
                "abs_max_axis",
                vec![dyn_t.clone(), Type::I64],
                dyn_t.clone(),
            ),
            ("channel_cv", vec![dyn_t.clone(), Type::I64], Type::F64),
            ("svd_ratio", vec![dyn_t.clone()], Type::F64),
            (
                "select_dim",
                vec![dyn_t.clone(), Type::I64, Type::I64],
                dyn_t.clone(),
            ),
            (
                "topk_indices",
                vec![dyn_t.clone(), Type::I64],
                dyn_t.clone(),
            ),
            (
                "quantize_per_channel",
                vec![dyn_t.clone(), Type::I64, Type::I64],
                Type::Quantized {
                    element: Box::new(Type::F64),
                    bits: 0,
                },
            ),
            (
                "quantize_residual",
                vec![dyn_t.clone(), Type::I64, Type::I64],
                dyn_t.clone(),
            ),
            (
                "quantize_asymmetric",
                vec![dyn_t.clone(), Type::I64, Type::I64],
                dyn_t.clone(),
            ),
        ];
        for (name, params, ret) in v3_builtins {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        let kv_builtins: Vec<(&str, Vec<Type>, Type)> = vec![
            (
                "kv_cache_create",
                vec![Type::I64, Type::I64, Type::I64],
                Type::Unknown,
            ),
            ("kv_cache_update", vec![Type::Unknown; 4], Type::Unknown),
            (
                "kv_cache_get_keys",
                vec![Type::Unknown, Type::I64],
                Type::Unknown,
            ),
            (
                "kv_cache_get_values",
                vec![Type::Unknown, Type::I64],
                Type::Unknown,
            ),
            ("kv_cache_len", vec![Type::Unknown], Type::I64),
            ("kv_cache_size_bytes", vec![Type::Unknown], Type::I64),
        ];
        for (name, params, ret) in kv_builtins {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // B5.L3: Calibration data builtins
        let cal_builtins: Vec<(&str, Vec<Type>, Type)> = vec![
            (
                "load_calibration",
                vec![Type::Str, Type::I64, Type::I64],
                dyn_t.clone(),
            ),
            (
                "save_calibration",
                vec![dyn_t.clone(), Type::Str],
                Type::Void,
            ),
            (
                "verify_orthogonal",
                vec![dyn_t.clone(), Type::F64],
                Type::Bool,
            ),
        ];
        for (name, params, ret) in cal_builtins {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // Layer builtins
        let layer_fns: Vec<(&str, Vec<Type>, Type)> = vec![
            ("layer_dense", vec![Type::I64, Type::I64], Type::Unknown),
            ("Dense", vec![Type::I64, Type::I64], Type::Unknown),
            (
                "layer_conv2d",
                vec![Type::I64, Type::I64, Type::I64, Type::I64, Type::I64],
                Type::Unknown,
            ),
            (
                "Conv2d",
                vec![Type::I64, Type::I64, Type::I64, Type::I64, Type::I64],
                Type::Unknown,
            ),
            (
                "layer_forward",
                vec![Type::Unknown, Type::Unknown],
                Type::Unknown,
            ),
            ("forward", vec![Type::Unknown, Type::Unknown], Type::Unknown),
            ("layer_params", vec![Type::Unknown], Type::Unknown),
            // V20: ML Advanced — Diffusion + RL
            ("diffusion_create", vec![Type::I64], Type::Unknown),
            (
                "diffusion_denoise",
                vec![Type::Unknown, Type::Unknown, Type::I64],
                Type::Unknown,
            ),
            ("rl_agent_create", vec![Type::I64, Type::I64], Type::Unknown),
            (
                "rl_agent_step",
                vec![Type::Unknown, Type::I64],
                Type::Unknown,
            ),
            // V20 Phase 4: RT Pipeline
            ("pipeline_create", vec![], Type::Unknown),
            (
                "pipeline_add_stage",
                vec![Type::Unknown, Type::Str, Type::Str],
                Type::Unknown,
            ),
            (
                "pipeline_run",
                vec![Type::Unknown, Type::Unknown],
                Type::Unknown,
            ),
            // V20 Phase 5: Accelerator
            ("accelerate", vec![Type::Str, Type::Unknown], Type::Unknown),
            // V21: Real threaded actors
            ("actor_spawn", vec![Type::Str, Type::Str], Type::I64),
            ("actor_send", vec![Type::I64, Type::Unknown], Type::Bool),
            ("actor_supervise", vec![Type::I64, Type::Str], Type::Str),
            ("actor_stop", vec![Type::I64], Type::Unknown),
            ("actor_status", vec![Type::I64], Type::Str),
            // V20 Phase 7: Const modules
            ("const_alloc", vec![Type::I64], Type::Unknown),
            ("const_size_of", vec![Type::Unknown], Type::I64),
            ("const_align_of", vec![Type::Unknown], Type::I64),
            // V26 A3.1: serialize_const() bridge — accepts any value, returns descriptor map
            ("const_serialize", vec![Type::Unknown], Type::Unknown),
            // V26 A3.2: parse_nat_expr() + eval_nat() bridge — evaluates a Nat expression
            // string like "5+3" or "N+1" with optional bindings map. Returns I64 or Null.
            (
                "const_eval_nat",
                vec![Type::Str, Type::Unknown],
                Type::Unknown,
            ),
            // V26 A3.3: ConstTraitRegistry bridge — query built-in const traits.
            ("const_trait_list", vec![], Type::Unknown),
            (
                "const_trait_implements",
                vec![Type::Str, Type::Str],
                Type::Bool,
            ),
            (
                "const_trait_resolve",
                vec![Type::Str, Type::Str, Type::Str],
                Type::Unknown,
            ),
        ];
        for (name, params, ret) in layer_fns {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }

        // Hardware detection builtins (v1.1)
        let hw_fns: Vec<(&str, Vec<Type>, Type)> = vec![
            ("hw_cpu_vendor", vec![], Type::Str),
            ("hw_cpu_arch", vec![], Type::Str),
            ("hw_has_avx2", vec![], Type::Bool),
            ("hw_has_avx512", vec![], Type::Bool),
            ("hw_has_amx", vec![], Type::Bool),
            ("hw_has_neon", vec![], Type::Bool),
            ("hw_has_sve", vec![], Type::Bool),
            ("hw_simd_width", vec![], Type::I64),
            // Accelerator registry builtins (v1.1 S4)
            ("hw_gpu_count", vec![], Type::I64),
            ("hw_npu_count", vec![], Type::I64),
            ("hw_best_accelerator", vec![], Type::Str),
        ];
        for (name, params, ret) in hw_fns {
            self.symbols.define(Symbol {
                name: name.to_string(),
                ty: Type::Function {
                    params,
                    ret: Box::new(ret),
                },
                mutable: false,
                span: Span::new(0, 0),
                used: false,
            });
        }
    }

    /// Registers built-in traits and their implementations for primitive types.
    pub(super) fn register_builtin_traits(&mut self) {
        // Built-in trait names (no methods needed for bound checking)
        let builtin_trait_names = [
            "Display",
            "Debug",
            "Clone",
            "Copy",
            "PartialEq",
            "Eq",
            "PartialOrd",
            "Ord",
            "Default",
            "Hash",
            "Effect", // Effect polymorphism marker trait
        ];
        for name in &builtin_trait_names {
            self.traits.entry(name.to_string()).or_default();
        }

        // Primitive types that implement all common traits
        let primitive_types = [
            "i8", "i16", "i32", "i64", "i128", "u8", "u16", "u32", "u64", "u128", "isize", "usize",
            "f32", "f64", "bool", "char",
        ];
        let all_traits = [
            "Display",
            "Debug",
            "Clone",
            "Copy",
            "PartialEq",
            "Eq",
            "PartialOrd",
            "Ord",
            "Default",
            "Hash",
        ];
        for ty in &primitive_types {
            for tr in &all_traits {
                self.trait_impls.insert((tr.to_string(), ty.to_string()));
            }
        }

        // String implements Display, Debug, Clone, PartialEq, Eq, Hash, Default
        for tr in &[
            "Display",
            "Debug",
            "Clone",
            "PartialEq",
            "Eq",
            "Hash",
            "Default",
        ] {
            self.trait_impls.insert((tr.to_string(), "str".to_string()));
            self.trait_impls
                .insert((tr.to_string(), "String".to_string()));
        }

        // Built-in Future<T> trait: fn poll(&mut self) -> Poll<T> (S4.2)
        self.traits.insert(
            "Future".to_string(),
            vec![TraitMethodSig {
                name: "poll".to_string(),
                param_types: vec![],
                ret_type: Type::Enum {
                    name: "Poll".to_string(),
                },
            }],
        );

        // Built-in Drop trait (already handled elsewhere, register name)
        self.traits.entry("Drop".to_string()).or_default();
    }

    /// Checks whether a concrete type satisfies a trait bound.
    /// Used by tests; will be integrated into trait constraint checking.
    #[allow(dead_code)]
    pub(super) fn type_satisfies_trait(&self, type_name: &str, trait_name: &str) -> bool {
        self.trait_impls
            .contains(&(trait_name.to_string(), type_name.to_string()))
    }

    /// Pre-registers additional known names as `Type::Unknown` symbols.
    ///
    /// Used by REPL / `eval_source()` to prevent false "undefined variable" errors
    /// for names defined in prior evaluation rounds.
    pub fn register_known_names(&mut self, names: &[String]) {
        for name in names {
            if self.symbols.lookup(name).is_none() {
                self.symbols.define(Symbol {
                    name: name.clone(),
                    ty: Type::Unknown,
                    mutable: true,
                    span: Span::new(0, 0),
                    used: true, // don't warn about unused
                });
            }
        }
    }

    /// First pass: register top-level declarations.
    pub(super) fn register_item(&mut self, item: &Item) {
        match item {
            Item::FnDef(fndef) => {
                // For generic functions, temporarily register type params so resolve_type works
                let generic_names: Vec<String> = fndef
                    .generic_params
                    .iter()
                    .map(|g| g.name.clone())
                    .collect();
                if !generic_names.is_empty() {
                    self.symbols
                        .push_scope_kind(crate::analyzer::scope::ScopeKind::Block);
                    for gp in &fndef.generic_params {
                        self.symbols.define(Symbol {
                            name: gp.name.clone(),
                            ty: Type::TypeVar(gp.name.clone()),
                            mutable: false,
                            span: gp.span,
                            used: true,
                        });
                    }
                }

                let param_types: Vec<Type> = fndef
                    .params
                    .iter()
                    .map(|p| self.resolve_type(&p.ty))
                    .collect();
                let ret_type = fndef
                    .return_type
                    .as_ref()
                    .map(|t| self.resolve_type(t))
                    .unwrap_or(Type::Void);
                // async fn wraps return type in Future<T>
                let effective_ret = if fndef.is_async {
                    Type::Future {
                        inner: Box::new(ret_type),
                    }
                } else {
                    ret_type
                };
                let fn_type = Type::Function {
                    params: param_types,
                    ret: Box::new(effective_ret),
                };

                if !generic_names.is_empty() {
                    let _ = self.symbols.pop_scope_unused();
                }

                self.symbols.define(Symbol {
                    name: fndef.name.clone(),
                    ty: fn_type,
                    mutable: false,
                    span: fndef.span,
                    used: false,
                });

                // P3 (Compass §6.3 / D3a): capture symbolic shape signatures
                // for per-call unification. Only fns whose annotations
                // mention a symbolic dim pay any cost.
                fn tensor_dims(t: &TypeExpr) -> Option<Vec<TensorDimExpr>> {
                    if let TypeExpr::Tensor { dims, .. } = t {
                        Some(dims.clone())
                    } else {
                        None
                    }
                }
                fn has_sym(dims: &Option<Vec<TensorDimExpr>>) -> bool {
                    dims.as_ref()
                        .is_some_and(|d| d.iter().any(|x| matches!(x, TensorDimExpr::Sym(_))))
                }
                let param_shapes: Vec<Option<Vec<TensorDimExpr>>> =
                    fndef.params.iter().map(|p| tensor_dims(&p.ty)).collect();
                let ret_shape = fndef.return_type.as_ref().and_then(tensor_dims);
                if param_shapes.iter().any(has_sym) || has_sym(&ret_shape) {
                    self.symbolic_fn_shapes.insert(
                        fndef.name.clone(),
                        SymbolicFnShape {
                            params: param_shapes,
                            ret: ret_shape,
                        },
                    );
                }

                // Track annotation context
                if let Some(ann) = &fndef.annotation {
                    match ann.name.as_str() {
                        "kernel" => {
                            self.kernel_fns.insert(fndef.name.clone());
                        }
                        "device" => {
                            self.device_fns.insert(fndef.name.clone());
                        }
                        "npu" => {
                            self.npu_fns.insert(fndef.name.clone());
                        }
                        _ => {}
                    }
                }
            }
            Item::StructDef(sdef) => {
                // For generic structs, register type params so T resolves to TypeVar("T")
                let has_generics = !sdef.generic_params.is_empty();
                if has_generics {
                    self.symbols
                        .push_scope_kind(crate::analyzer::scope::ScopeKind::Block);
                    for gp in &sdef.generic_params {
                        self.symbols.define(Symbol {
                            name: gp.name.clone(),
                            ty: Type::TypeVar(gp.name.clone()),
                            mutable: false,
                            span: gp.span,
                            used: true,
                        });
                    }
                }
                let mut fields = HashMap::new();
                for field in &sdef.fields {
                    fields.insert(field.name.clone(), self.resolve_type(&field.ty));
                }
                if has_generics {
                    self.symbols.pop_scope();
                }
                // Track @message structs for IPC type safety
                if let Some(ref ann) = sdef.annotation {
                    if ann.name == "message" {
                        self.message_structs.insert(sdef.name.clone());

                        // Assign unique message ID
                        let msg_id = self.next_message_id;
                        self.message_ids.insert(sdef.name.clone(), msg_id);
                        self.next_message_id += 1;

                        // Validate: @message structs must fit in 64 bytes
                        // Layout: type_id(8) + data(56) = 64 bytes max
                        // Each field is 8 bytes (i64/f64/ptr)
                        let estimated_size = 8 + sdef.fields.len() * 8; // header + fields
                        if estimated_size > 64 {
                            self.errors.push(SemanticError::MessageTooLarge {
                                name: sdef.name.clone(),
                                size: estimated_size,
                                span: sdef.span,
                            });
                        }
                    }
                }
                self.symbols.define(Symbol {
                    name: sdef.name.clone(),
                    ty: Type::Struct {
                        name: sdef.name.clone(),
                        fields,
                    },
                    mutable: false,
                    span: sdef.span,
                    used: false,
                });
            }
            Item::UnionDef(udef) => {
                let mut fields = HashMap::new();
                for field in &udef.fields {
                    fields.insert(field.name.clone(), self.resolve_type(&field.ty));
                }
                self.symbols.define(Symbol {
                    name: udef.name.clone(),
                    ty: Type::Struct {
                        name: udef.name.clone(),
                        fields,
                    },
                    mutable: false,
                    span: udef.span,
                    used: false,
                });
            }
            Item::EnumDef(edef) => {
                // For generic enums, temporarily register type params as Unknown
                let has_generics = !edef.generic_params.is_empty();
                if has_generics {
                    self.symbols
                        .push_scope_kind(crate::analyzer::scope::ScopeKind::Block);
                    for gp in &edef.generic_params {
                        self.symbols.define(Symbol {
                            name: gp.name.clone(),
                            ty: Type::TypeVar(gp.name.clone()),
                            mutable: false,
                            span: gp.span,
                            used: true,
                        });
                    }
                }

                self.symbols.define(Symbol {
                    name: edef.name.clone(),
                    ty: Type::Enum {
                        name: edef.name.clone(),
                    },
                    mutable: false,
                    span: edef.span,
                    used: false,
                });
                // Track variant names for exhaustiveness checking
                let variant_names: Vec<String> =
                    edef.variants.iter().map(|v| v.name.clone()).collect();
                self.enum_variants.insert(edef.name.clone(), variant_names);
                // Register variants
                for variant in &edef.variants {
                    if variant.fields.is_empty() {
                        self.symbols.define(Symbol {
                            name: variant.name.clone(),
                            ty: Type::Enum {
                                name: edef.name.clone(),
                            },
                            mutable: false,
                            span: variant.span,
                            used: false,
                        });
                    } else {
                        let field_types: Vec<Type> = variant
                            .fields
                            .iter()
                            .map(|f| self.resolve_type(f))
                            .collect();
                        self.symbols.define(Symbol {
                            name: variant.name.clone(),
                            ty: Type::Function {
                                params: field_types,
                                ret: Box::new(Type::Enum {
                                    name: edef.name.clone(),
                                }),
                            },
                            mutable: false,
                            span: variant.span,
                            used: false,
                        });
                    }
                }

                if has_generics {
                    let _ = self.symbols.pop_scope_unused();
                }
            }
            Item::ConstDef(cdef) => {
                let is_inferred = matches!(&cdef.ty, TypeExpr::Simple { name, .. } if name == "_");
                let ty = if is_inferred {
                    self.check_expr(&cdef.value)
                } else {
                    self.resolve_type(&cdef.ty)
                };
                self.symbols.define(Symbol {
                    name: cdef.name.clone(),
                    ty,
                    mutable: false,
                    span: cdef.span,
                    used: false,
                });
            }
            Item::ServiceDef(svc) => {
                for h in &svc.handlers {
                    self.register_item(&Item::FnDef(h.clone()));
                }
            }
            Item::StaticDef(sdef) => {
                let is_inferred = matches!(&sdef.ty, TypeExpr::Simple { name, .. } if name == "_");
                let ty = if is_inferred {
                    self.check_expr(&sdef.value)
                } else {
                    self.resolve_type(&sdef.ty)
                };
                self.symbols.define(Symbol {
                    name: sdef.name.clone(),
                    ty,
                    mutable: sdef.is_mut,
                    span: sdef.span,
                    used: false,
                });
            }
            Item::ImplBlock(impl_block) => {
                self.register_impl_block(impl_block);
            }
            Item::ModDecl(mod_decl) => {
                self.register_mod_decl(mod_decl);
            }
            Item::UseDecl(use_decl) => {
                self.register_use_decl(use_decl);
            }
            Item::TraitDef(tdef) => {
                self.register_trait_def(tdef);
            }
            Item::ExternFn(efn) => {
                self.register_extern_fn(efn);
            }
            Item::TypeAlias(ta) => {
                self.register_type_alias(ta);
            }
            Item::EffectDecl(ed) => {
                // Register effect declarations in first pass so functions with
                // `with EffectName` clauses can resolve them in second pass.
                let kind = crate::analyzer::effects::effect_kind_from_name(&ed.name)
                    .unwrap_or(crate::analyzer::effects::EffectKind::State);
                let ops: Vec<crate::analyzer::effects::EffectOp> = ed
                    .operations
                    .iter()
                    .map(|op| {
                        let param_type_names: Vec<String> = op
                            .params
                            .iter()
                            .map(|(_, ty)| match ty {
                                crate::parser::ast::TypeExpr::Simple { name, .. } => name.clone(),
                                other => format!("{other:?}"),
                            })
                            .collect();
                        let ret_type_name =
                            op.return_type
                                .as_ref()
                                .map_or("void".to_string(), |t| match t {
                                    crate::parser::ast::TypeExpr::Simple { name, .. } => {
                                        name.clone()
                                    }
                                    other => format!("{other:?}"),
                                });
                        crate::analyzer::effects::EffectOp::new(
                            op.name.clone(),
                            param_type_names,
                            ret_type_name,
                        )
                    })
                    .collect();
                let decl = crate::analyzer::effects::EffectDecl::new(ed.name.clone(), kind, ops);
                if self.effect_registry.register(decl).is_err() {
                    self.errors.push(SemanticError::DuplicateEffectDecl {
                        name: ed.name.clone(),
                        span: ed.span,
                    });
                }
                // Register each effect operation as a known function symbol.
                for op in &ed.operations {
                    let qualified = format!("{}::{}", ed.name, op.name);
                    let ret_ty = op
                        .return_type
                        .as_ref()
                        .map(|t| self.resolve_type(t))
                        .unwrap_or(Type::Void);
                    let param_types: Vec<Type> = op
                        .params
                        .iter()
                        .map(|(_, ty)| self.resolve_type(ty))
                        .collect();
                    self.symbols.define(crate::analyzer::scope::Symbol::new(
                        qualified,
                        Type::Function {
                            params: param_types,
                            ret: Box::new(ret_ty),
                        },
                        false,
                        ed.span,
                    ));
                }
            }
            Item::EffectComposition(ec) => {
                // Register composed effects in first pass.
                let comp = crate::analyzer::effects::EffectComposition::new(
                    &ec.name,
                    ec.components.clone(),
                );
                match comp.resolve(&self.effect_registry) {
                    Ok(merged) => {
                        for op in &merged.operations {
                            let qualified = format!("{}::{}", ec.name, op.name);
                            let ret_ty = resolve_type_name(&op.return_type);
                            let param_types: Vec<Type> = op
                                .param_types
                                .iter()
                                .map(|p| resolve_type_name(p))
                                .collect();
                            self.symbols.define(crate::analyzer::scope::Symbol::new(
                                qualified,
                                Type::Function {
                                    params: param_types,
                                    ret: Box::new(ret_ty),
                                },
                                false,
                                ec.span,
                            ));
                        }
                        let _ = self.effect_registry.register(merged);
                    }
                    Err(_) => {
                        self.errors.push(SemanticError::UndefinedVariable {
                            name: format!("effect composition '{}': component not found", ec.name),
                            span: ec.span,
                            suggestion: None,
                        });
                    }
                }
            }
            Item::MacroRulesDef(def) => {
                self.user_macros.insert(def.name.clone());
            }
            _ => {}
        }
    }

    /// Registers a trait definition, storing its method signatures.
    fn register_trait_def(&mut self, tdef: &crate::parser::ast::TraitDef) {
        let mut method_sigs = Vec::new();
        let mut seen_methods = std::collections::HashSet::new();

        for method in &tdef.methods {
            if !seen_methods.insert(method.name.clone()) {
                self.errors.push(SemanticError::DuplicateDefinition {
                    name: method.name.clone(),
                    span: method.span,
                });
                continue;
            }

            let param_types: Vec<Type> = method
                .params
                .iter()
                .map(|p| self.resolve_type(&p.ty))
                .collect();
            let ret_type = method
                .return_type
                .as_ref()
                .map(|t| self.resolve_type(t))
                .unwrap_or(Type::Void);

            method_sigs.push(TraitMethodSig {
                name: method.name.clone(),
                param_types,
                ret_type,
            });
        }

        self.traits.insert(tdef.name.clone(), method_sigs.clone());

        // Auto-generate client stub struct + methods for protocol definitions
        if tdef.is_protocol {
            let client_name = format!("{}Client", tdef.name);

            // Register client struct with pid field
            let mut client_fields = HashMap::new();
            client_fields.insert("pid".to_string(), Type::I64);

            self.symbols.define(Symbol {
                name: client_name.clone(),
                ty: Type::Struct {
                    name: client_name.clone(),
                    fields: client_fields,
                },
                mutable: false,
                span: tdef.span,
                used: false,
            });

            // Register each protocol method as {Client}_{method}(pid, args...) -> ret
            for msig in &method_sigs {
                let mut params = vec![Type::I64]; // self.pid
                params.extend(msig.param_types.clone());
                let fn_name = format!("{}_{}", client_name, msig.name);
                self.symbols.define(Symbol {
                    name: fn_name,
                    ty: Type::Function {
                        params,
                        ret: Box::new(msig.ret_type.clone()),
                    },
                    mutable: false,
                    span: tdef.span,
                    used: false,
                });
            }

            // Store protocol client name for validation
            self.protocol_clients.insert(client_name);
        }
    }

    /// Registers a type alias, resolving the target type.
    fn register_type_alias(&mut self, ta: &TypeAlias) {
        let resolved = self.resolve_type(&ta.ty);
        self.type_aliases.insert(ta.name.clone(), resolved);
    }

    /// Registers an extern function declaration in the symbol table.
    ///
    /// Validates that all parameter types and the return type are FFI-safe.
    /// FFI-safe types: bool, i8-i64, u8-u64, isize, usize, f32, f64, void.
    fn register_extern_fn(&mut self, efn: &ExternFn) {
        let param_types: Vec<Type> = efn
            .params
            .iter()
            .map(|p| self.resolve_type(&p.ty))
            .collect();
        let ret_type = efn
            .return_type
            .as_ref()
            .map(|t| self.resolve_type(t))
            .unwrap_or(Type::Void);

        // Validate FFI-safe types
        for (i, ty) in param_types.iter().enumerate() {
            if !self.is_ffi_safe(ty) {
                self.errors.push(SemanticError::FfiUnsafeType {
                    ty: format!("{:?}", ty),
                    func: efn.name.clone(),
                    span: efn.params[i].span,
                });
            }
        }
        if !self.is_ffi_safe(&ret_type) {
            self.errors.push(SemanticError::FfiUnsafeType {
                ty: format!("{:?}", ret_type),
                func: efn.name.clone(),
                span: efn.span,
            });
        }

        let fn_type = Type::Function {
            params: param_types,
            ret: Box::new(ret_type),
        };
        self.symbols.define(Symbol {
            name: efn.name.clone(),
            ty: fn_type,
            mutable: false,
            span: efn.span,
            used: false,
        });
    }

    /// Returns `true` if the type is FFI-safe (can cross the C ABI boundary).
    fn is_ffi_safe(&self, ty: &Type) -> bool {
        matches!(
            ty,
            Type::Void
                | Type::Bool
                | Type::I8
                | Type::I16
                | Type::I32
                | Type::I64
                | Type::U8
                | Type::U16
                | Type::U32
                | Type::U64
                | Type::ISize
                | Type::USize
                | Type::F32
                | Type::F64
                | Type::IntLiteral
                | Type::FloatLiteral
        )
    }

    /// Registers impl block methods in the symbol table.
    fn register_impl_block(&mut self, impl_block: &ImplBlock) {
        let mut impl_method_names: Vec<String> = Vec::new();

        for method in &impl_block.methods {
            impl_method_names.push(method.name.clone());

            // Validate `self` parameter placement
            for (i, param) in method.params.iter().enumerate() {
                if param.name == "self" && i != 0 {
                    self.errors.push(SemanticError::TypeMismatch {
                        expected: "self must be the first parameter".into(),
                        found: format!("self at position {}", i + 1),
                        span: param.span,
                        hint: None,
                    });
                }
            }

            let param_types: Vec<Type> = method
                .params
                .iter()
                .map(|p| {
                    if p.name == "self" {
                        let struct_ty = Type::Struct {
                            name: impl_block.target_type.clone(),
                            fields: HashMap::new(),
                        };
                        // Handle &self / &mut self sugar
                        match &p.ty {
                            crate::parser::ast::TypeExpr::Reference { mutable, .. } => {
                                if *mutable {
                                    Type::RefMut(Box::new(struct_ty), None)
                                } else {
                                    Type::Ref(Box::new(struct_ty), None)
                                }
                            }
                            _ => struct_ty,
                        }
                    } else {
                        self.resolve_type(&p.ty)
                    }
                })
                .collect();
            let ret_type = method
                .return_type
                .as_ref()
                .map(|t| self.resolve_type(t))
                .unwrap_or(Type::Void);

            // Register as qualified name: TypeName::method
            let qualified = format!("{}::{}", impl_block.target_type, method.name);
            self.symbols.define(Symbol {
                name: qualified,
                ty: Type::Function {
                    params: param_types,
                    ret: Box::new(ret_type),
                },
                mutable: false,
                span: method.span,
                used: false,
            });
        }

        // If this is a trait impl (`impl Trait for Type`), validate completeness + signatures
        if let Some(trait_name) = &impl_block.trait_name {
            if let Some(trait_methods) = self.traits.get(trait_name).cloned() {
                for tm in &trait_methods {
                    if !impl_method_names.contains(&tm.name) {
                        // Missing method
                        self.errors.push(SemanticError::MissingField {
                            struct_name: format!(
                                "impl {} for {}",
                                trait_name, impl_block.target_type
                            ),
                            field: tm.name.clone(),
                            span: impl_block.span,
                        });
                    } else {
                        // Method exists — verify signature matches
                        if let Some(impl_method) =
                            impl_block.methods.iter().find(|m| m.name == tm.name)
                        {
                            let impl_param_types: Vec<Type> = impl_method
                                .params
                                .iter()
                                .map(|p| {
                                    if p.name == "self" {
                                        Type::Struct {
                                            name: impl_block.target_type.clone(),
                                            fields: HashMap::new(),
                                        }
                                    } else {
                                        self.resolve_type(&p.ty)
                                    }
                                })
                                .collect();
                            let impl_ret = impl_method
                                .return_type
                                .as_ref()
                                .map(|t| self.resolve_type(t))
                                .unwrap_or(Type::Void);

                            // Check parameter count (excluding self for comparison)
                            let trait_non_self: Vec<&Type> = tm
                                .param_types
                                .iter()
                                .filter(|t| !matches!(t, Type::Unknown))
                                .collect();
                            let impl_non_self: Vec<&Type> = impl_param_types
                                .iter()
                                .filter(|t| {
                                    !matches!(t, Type::Struct { name, .. } if name == &impl_block.target_type)
                                })
                                .collect();

                            if impl_method.params.len() != tm.param_types.len() {
                                self.errors
                                    .push(SemanticError::TraitMethodSignatureMismatch {
                                        method: tm.name.clone(),
                                        trait_name: trait_name.clone(),
                                        target_type: impl_block.target_type.clone(),
                                        detail: format!(
                                            "expected {} parameters, found {}",
                                            tm.param_types.len(),
                                            impl_method.params.len()
                                        ),
                                        span: impl_method.span,
                                    });
                            } else {
                                // Check return type
                                if !types_compatible(&tm.ret_type, &impl_ret) {
                                    self.errors
                                        .push(SemanticError::TraitMethodSignatureMismatch {
                                            method: tm.name.clone(),
                                            trait_name: trait_name.clone(),
                                            target_type: impl_block.target_type.clone(),
                                            detail: format!(
                                                "expected return type {:?}, found {:?}",
                                                tm.ret_type, impl_ret
                                            ),
                                            span: impl_method.span,
                                        });
                                }

                                // Check non-self parameter types
                                for (i, (trait_t, impl_t)) in
                                    trait_non_self.iter().zip(impl_non_self.iter()).enumerate()
                                {
                                    if !types_compatible(trait_t, impl_t) {
                                        self.errors.push(
                                            SemanticError::TraitMethodSignatureMismatch {
                                                method: tm.name.clone(),
                                                trait_name: trait_name.clone(),
                                                target_type: impl_block.target_type.clone(),
                                                detail: format!(
                                                    "parameter {} has type {:?}, expected {:?}",
                                                    i + 1,
                                                    impl_t,
                                                    trait_t
                                                ),
                                                span: impl_method.span,
                                            },
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                // Record that this type implements this trait
                self.trait_impls
                    .insert((trait_name.clone(), impl_block.target_type.clone()));
            }
            // If trait not found, it might just not be defined yet — no error
        }
    }

    /// Registers items inside a module declaration with qualified names.
    fn register_mod_decl(&mut self, mod_decl: &ModDecl) {
        self.register_mod_items(&mod_decl.name, &mod_decl.body);
    }

    /// Registers module items with a given prefix for qualified names.
    fn register_mod_items(&mut self, prefix: &str, body: &Option<Vec<Item>>) {
        if let Some(items) = body {
            for item in items {
                match item {
                    Item::FnDef(fndef) => {
                        let param_types: Vec<Type> = fndef
                            .params
                            .iter()
                            .map(|p| self.resolve_type(&p.ty))
                            .collect();
                        let ret_type = fndef
                            .return_type
                            .as_ref()
                            .map(|t| self.resolve_type(t))
                            .unwrap_or(Type::Void);
                        let qualified = format!("{}::{}", prefix, fndef.name);
                        self.symbols.define(Symbol {
                            name: qualified,
                            ty: Type::Function {
                                params: param_types,
                                ret: Box::new(ret_type),
                            },
                            mutable: false,
                            span: fndef.span,
                            used: false,
                        });
                    }
                    Item::ConstDef(cdef) => {
                        let is_inferred = matches!(
                            &cdef.ty,
                            TypeExpr::Simple { name, .. } if name == "_"
                        );
                        let ty = if is_inferred {
                            self.check_expr(&cdef.value)
                        } else {
                            self.resolve_type(&cdef.ty)
                        };
                        let qualified = format!("{}::{}", prefix, cdef.name);
                        self.symbols.define(Symbol {
                            name: qualified,
                            ty,
                            mutable: false,
                            span: cdef.span,
                            used: false,
                        });
                    }
                    Item::ModDecl(inner) => {
                        // Nested module: register with outer::inner:: prefix
                        let nested_prefix = format!("{}::{}", prefix, inner.name);
                        self.register_mod_items(&nested_prefix, &inner.body);
                    }
                    _ => {
                        self.register_item(item);
                    }
                }
            }
        }
    }

    /// Returns the file that `use <module>` brings in, if there is one:
    /// `<module>.fj` next to the file under analysis, where the interpreter
    /// looks, and after that in the working directory, `src/` and `lib/`.
    fn imported_file(&self, module: &str) -> Option<std::path::PathBuf> {
        let name = format!("{module}.fj");
        let beside = self.source_dir.as_ref().map(|dir| dir.join(&name));
        let elsewhere = ["", "src", "lib"]
            .into_iter()
            .map(|dir| std::path::Path::new(dir).join(&name));
        beside
            .into_iter()
            .chain(elsewhere)
            .find(|file| file.exists())
    }

    /// Brings in `file` for the `use` declaration at `span`: its items are
    /// registered here, and the file is analysed as a program of its own.
    /// Whatever is wrong in it is reported at the `use` declaration (SE026).
    ///
    /// The file used to be registered only: a type error, an undefined name
    /// or a context violation in it passed `fj check` of the importing file.
    fn import_file(&mut self, file: &std::path::Path, span: Span) {
        let canonical = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
        if self.importing.contains(&canonical) {
            return; // already being analysed further out: files that import each other
        }
        let shown = file.display().to_string();
        let failed = |line: u32, col: u32, message: String| SemanticError::ImportedFileError {
            file: shown.clone(),
            line,
            col,
            message,
            span,
        };
        let source = match std::fs::read_to_string(file) {
            Ok(source) => source,
            Err(e) => {
                return self
                    .errors
                    .push(failed(0, 0, format!("cannot read the file: {e}")));
            }
        };
        let parsed = crate::lexer::tokenize(&source)
            .map_err(|errors| errors.iter().map(|e| e.to_string()).collect::<Vec<_>>())
            .and_then(|tokens| {
                crate::parser::parse(tokens)
                    .map_err(|errors| errors.iter().map(|e| e.to_string()).collect())
            });
        let program = match parsed {
            Ok(program) => program,
            Err(messages) => {
                return self
                    .errors
                    .extend(messages.into_iter().map(|m| failed(0, 0, m)));
            }
        };

        self.importing.push(canonical);
        for item in &program.items {
            self.register_item(item);
        }
        let mut checker = TypeChecker::new();
        checker.strict_ownership = self.strict_ownership;
        checker.source_dir = file.parent().map(std::path::Path::to_path_buf);
        checker.importing = self.importing.clone();
        if let Err(errors) = checker.analyze(&program) {
            for error in errors.iter().filter(|e| !e.is_warning()) {
                let (line, col) = line_and_column(&source, error.span().start);
                self.errors.push(failed(line, col, error.to_string()));
            }
        }
        self.importing.pop();
    }

    /// Registers use declarations by aliasing qualified names to short names.
    fn register_use_decl(&mut self, use_decl: &UseDecl) {
        let path = &use_decl.path;

        // V15 I2.3: File-based module import.
        // If `use <name>` with single segment, try to find <name>.fj and register its symbols.
        if path.len() == 1 && matches!(use_decl.kind, UseKind::Simple) {
            if let Some(file) = self.imported_file(&path[0]) {
                self.import_file(&file, use_decl.span);
            }
        }

        match &use_decl.kind {
            UseKind::Simple => {
                if path.len() >= 2 {
                    let mod_path = path[..path.len() - 1].join("::");
                    let item_name = &path[path.len() - 1];
                    let qualified = format!("{}::{}", mod_path, item_name);
                    if let Some(sym) = self.symbols.lookup(&qualified) {
                        self.symbols.define(Symbol {
                            name: item_name.clone(),
                            ty: sym.ty.clone(),
                            mutable: false,
                            span: use_decl.span,
                            used: false,
                        });
                    }
                    // Track for unused import detection
                    self.imports.push((path.join("::"), use_decl.span, false));
                }
            }
            UseKind::Glob => {
                // Glob import: find all symbols with the module prefix
                // and register them with their short names
                let mod_path = path.join("::");
                let symbols = self.symbols.find_with_prefix(&mod_path);
                let prefix_len = mod_path.len() + 2; // "mod::" prefix
                for sym in symbols {
                    if sym.name.len() > prefix_len {
                        let short_name = sym.name[prefix_len..].to_string();
                        // Only import direct children (no nested ::)
                        if !short_name.contains("::") {
                            self.symbols.define(Symbol {
                                name: short_name,
                                ty: sym.ty.clone(),
                                mutable: false,
                                span: use_decl.span,
                                used: false,
                            });
                        }
                    }
                }
            }
            UseKind::Group(names) => {
                let mod_path = path.join("::");
                for name in names {
                    let qualified = format!("{}::{}", mod_path, name);
                    if let Some(sym) = self.symbols.lookup(&qualified) {
                        self.symbols.define(Symbol {
                            name: name.clone(),
                            ty: sym.ty.clone(),
                            mutable: false,
                            span: use_decl.span,
                            used: false,
                        });
                    }
                }
            }
        }
    }
}

/// Maps a type name string to the corresponding `Type`.
fn resolve_type_name(name: &str) -> Type {
    match name {
        "void" => Type::Void,
        "never" => Type::Never,
        "bool" => Type::Bool,
        "i8" => Type::I8,
        "i16" => Type::I16,
        "i32" => Type::I32,
        "i64" => Type::I64,
        "i128" => Type::I128,
        "isize" => Type::ISize,
        "u8" => Type::U8,
        "u16" => Type::U16,
        "u32" => Type::U32,
        "u64" => Type::U64,
        "u128" => Type::U128,
        "usize" => Type::USize,
        "f32" => Type::F32,
        "f64" => Type::F64,
        "str" => Type::Str,
        "char" => Type::Char,
        other => Type::Named(other.to_string()),
    }
}

/// Returns the 1-indexed line and column of the byte offset `at` in
/// `source`.
fn line_and_column(source: &str, at: usize) -> (u32, u32) {
    let before = source.get(..at).unwrap_or(source);
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line as u32, col as u32)
}
