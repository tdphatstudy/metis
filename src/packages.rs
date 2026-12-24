//! Names the command that installs an optional tool on this distribution. Metis never runs it:
//! a browser has no business holding administrator rights.

/// What to do to get `packages`, given by their Debian names.
pub fn install(packages: &str) -> String {
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    advice(&release, packages)
}

fn advice(release: &str, packages: &str) -> String {
    let field = |name: &str| {
        release
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
            .unwrap_or_default()
            .trim_matches(['"', '\''])
    };
    // The distribution itself first, then what it is derived from.
    let families = std::iter::once(field("ID")).chain(field("ID_LIKE").split_whitespace());
    // Red Hat's derivatives name Fedora as a relative but do not carry these packages.
    let red_hat = field("ID_LIKE").split_whitespace().any(|id| id == "rhel");
    for family in families {
        return match family {
            "debian" | "ubuntu" => format!("sudo apt install {packages}"),
            "arch" => format!("sudo pacman -S {packages}"),
            "fedora" if !red_hat => {
                let packages = packages.replace("ffmpeg", "ffmpeg-free");
                format!("sudo dnf install {packages}")
            }
            _ => continue,
        };
    }
    format!("install {packages} with your package manager")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_fits_the_distribution() {
        for (release, expected) in [
            (
                "NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\n",
                "sudo apt install mpv ffmpeg",
            ),
            ("ID=debian\n", "sudo apt install mpv ffmpeg"),
            (
                "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n",
                "sudo apt install mpv ffmpeg",
            ),
            ("ID=fedora\n", "sudo dnf install mpv ffmpeg-free"),
            ("ID='arch'\n", "sudo pacman -S mpv ffmpeg"),
            (
                "ID=\"rocky\"\nID_LIKE=\"rhel centos fedora\"\n",
                "install mpv ffmpeg with your package manager",
            ),
            ("", "install mpv ffmpeg with your package manager"),
        ] {
            assert_eq!(advice(release, "mpv ffmpeg"), expected, "{release}");
        }
    }
}
