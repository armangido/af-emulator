//! Cross-check helper: `crypto_vectors enc` prints ciphertexts for fixed inputs;
//! `crypto_vectors dec <kind> <hex>` decrypts one (used against the Python server's helpers).
use af_net::crypto::*;

const KEY: [u8; 16] = *b"0123456789abcdef";

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("enc") => {
            for n in [0usize, 1, 5, 10, 11, 15, 16, 17, 31, 40] {
                let p: Vec<u8> = (0..n as u8).map(|b| b.wrapping_mul(7)).collect();
                println!("mode3 {} {}", hex(&p), hex(&mode3_encrypt(&KEY, &p)));
                println!("mode4 {} {}", hex(&p), hex(&mode4_encrypt(&KEY, &p)));
                if n > 0 {
                    println!("ap {} {}", hex(&p), hex(&ap_encrypt(&KEY, &p).unwrap()));
                }
                println!("tea {} {}", hex(&p), hex(&qqtea_encrypt(&p, b"aaaaaaaaaaaaaaaa")));
            }
        }
        Some("dec") => {
            let c = unhex(&args[3]);
            let p = match args[2].as_str() {
                "mode3" => mode3_decrypt(&KEY, &c),
                "mode4" => mode4_decrypt(&KEY, &c),
                "ap" => ap_decrypt(&KEY, &c),
                "tea" => qqtea_decrypt(&c, b"aaaaaaaaaaaaaaaa"),
                _ => panic!("kind"),
            };
            println!("{}", hex(&p.unwrap()));
        }
        _ => eprintln!("usage: crypto_vectors enc | dec <mode3|mode4|ap|tea> <hex>"),
    }
}
