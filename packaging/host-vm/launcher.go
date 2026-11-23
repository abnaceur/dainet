// DAInet's Windows and macOS launchers run the same signed Linux desktop in a private VM.
package main

import (
	"bufio"
	"crypto/sha512"
	"errors"
	"fmt"
	"io"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strconv"
	"strings"
	"time"
)

const imageURL = "https://cloud.debian.org/images/cloud/bookworm/20261117-2665/debian-12-generic-amd64-20261117-2665.qcow2"
const imageHash = "d597a8b422a0fa7f7cf1a0477d23be7f7514f32e57ccb8d0c69156e1be4a7e1712fb64aee6298520d70aa573b801d0cfe3392ab5de39829728760c0cf99ef4ec"
const ramMiB = 3072

func qemuTool(name string) (string, error) {
	locations := []string{"/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"}
	if runtime.GOOS == "windows" {
		name += ".exe"
		locations = []string{filepath.Join(os.Getenv("ProgramFiles"), "qemu")}
	}
	for _, dir := range locations {
		file := filepath.Join(dir, name)
		if info, err := os.Stat(file); err == nil && info.Mode().IsRegular() {
			return file, nil
		}
	}
	path, err := exec.LookPath(name)
	if err != nil {
		return "", fmt.Errorf("install the 64-bit QEMU tools first, then reopen DAInet (missing %s). See https://www.qemu.org/download/", name)
	}
	return path, nil
}

// Download to a separate file, authenticate before resize, and never replace an existing node disk.
func initializeDisk(dir, disk, imageTool string) error {
	if info, err := os.Lstat(disk); err == nil {
		if !info.Mode().IsRegular() || info.Size() == 0 {
			return errors.New("existing VM disk is not a regular nonempty file")
		}
		return nil
	} else if !os.IsNotExist(err) {
		return err
	}
	tmp, err := os.CreateTemp(dir, ".debian-*.qcow2")
	if err != nil {
		return err
	}
	defer os.Remove(tmp.Name())
	defer tmp.Close()
	fmt.Println("Downloading the Debian 12 desktop base (about 428 MiB). The SHA-512 digest is checked before boot.")
	client := http.Client{Timeout: 30 * time.Minute}
	response, err := client.Get(imageURL)
	if err != nil {
		return err
	}
	defer response.Body.Close()
	if response.StatusCode != http.StatusOK {
		return fmt.Errorf("Debian download returned %s", response.Status)
	}
	hash := sha512.New()
	const maxImageSize = 600 << 20
	size, err := io.Copy(io.MultiWriter(tmp, hash), io.LimitReader(response.Body, maxImageSize+1))
	if err != nil {
		return err
	}
	if size > maxImageSize || fmt.Sprintf("%x", hash.Sum(nil)) != imageHash {
		return errors.New("Debian image checksum mismatch; installation stopped")
	}
	if err = tmp.Close(); err != nil {
		return err
	}
	resize := exec.Command(imageTool, "resize", "-f", "qcow2", tmp.Name(), "24G")
	if out, err := resize.CombinedOutput(); err != nil {
		return fmt.Errorf("creating guest disk: %w: %s", err, out)
	}
	// Hard-link publication is atomic and fails if a concurrent installer won the race.
	if err = os.Link(tmp.Name(), disk); err != nil {
		return fmt.Errorf("publishing the private VM disk: %w; reopen DAInet to retry", err)
	}
	return nil
}

func availableMiB() (int64, error) {
	if runtime.GOOS == "windows" {
		ps := filepath.Join(os.Getenv("SystemRoot"), "System32", "WindowsPowerShell", "v1.0", "powershell.exe")
		output, err := exec.Command(ps, "-NoProfile", "-NonInteractive", "-Command", "(Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory").Output()
		if err != nil {
			return 0, err
		}
		kb, err := strconv.ParseInt(strings.TrimSpace(string(output)), 10, 64)
		return kb / 1024, err
	}
	report, err := exec.Command("/usr/bin/vm_stat").Output()
	if err != nil {
		return 0, err
	}
	var pageSize, free, inactive int64
	for _, line := range strings.Split(string(report), "\n") {
		switch {
		case strings.HasPrefix(line, "Mach Virtual Memory Statistics:"):
			fmt.Sscanf(line, "Mach Virtual Memory Statistics: (page size of %d bytes)", &pageSize)
		case strings.HasPrefix(line, "Pages free:"):
			fmt.Sscanf(line, "Pages free: %d", &free)
		case strings.HasPrefix(line, "Pages inactive:"):
			fmt.Sscanf(line, "Pages inactive: %d", &inactive)
		}
	}
	if pageSize <= 0 || free+inactive <= 0 {
		return 0, errors.New("could not read available macOS memory")
	}
	return (free + inactive) * pageSize / (1 << 20), nil
}

func run() error {
	emulator, err := qemuTool("qemu-system-x86_64")
	if err != nil {
		return err
	}
	imageTool, err := qemuTool("qemu-img")
	if err != nil {
		return err
	}
	available, err := availableMiB()
	if err != nil {
		return fmt.Errorf("checking available host memory: %w", err)
	}
	if available < ramMiB+1024 {
		return fmt.Errorf("DAInet needs 4 GiB of available host memory before starting its 3 GiB guest; currently %d MiB available", available)
	}
	location, err := os.Executable()
	if err != nil {
		return err
	}
	seed := filepath.Join(filepath.Dir(location), "seed.iso")
	state := os.Getenv("LOCALAPPDATA")
	accel := "whpx:tcg"
	if runtime.GOOS == "darwin" {
		seed = filepath.Join(filepath.Dir(location), "..", "Resources", "seed.iso")
		home, err := os.UserHomeDir()
		if err != nil {
			return err
		}
		state = filepath.Join(home, "Library", "Application Support")
		accel = "tcg"
		if runtime.GOARCH == "amd64" {
			accel = "hvf:tcg"
		}
	}
	if !filepath.IsAbs(state) {
		return errors.New("cannot locate the per-user application data directory")
	}
	seed, err = filepath.Abs(seed)
	if err != nil {
		return err
	}
	if info, err := os.Stat(seed); err != nil || !info.Mode().IsRegular() {
		return errors.New("installation media missing; reinstall the launcher")
	}
	dir := filepath.Join(state, "DAInet", "Guest")
	if err = os.MkdirAll(dir, 0700); err != nil {
		return err
	}
	disk := filepath.Join(dir, "desktop.qcow2")
	if err = initializeDisk(dir, disk, imageTool); err != nil {
		return err
	}
	fmt.Println("Starting DAInet with 3 GiB RAM and two virtual CPUs. First boot installs the desktop, then asks you to choose a password for the guest account named dainet-owner.")
	fmt.Println("Use the guest desktop to open DAInet and the join guide. Shut down from the guest menu before closing this window.")
	args := []string{"-name", "DAInet desktop", "-machine", "accel=" + accel, "-m", strconv.Itoa(ramMiB), "-smp", "2", "-boot", "c", "-vga", "std", "-device", "qemu-xhci", "-device", "usb-tablet", "-monitor", "none", "-serial", "null", "-nic", "user,model=virtio-net-pci", "-drive", "file=desktop.qcow2,if=virtio,format=qcow2", "-cdrom", seed}
	vm := exec.Command(emulator, args...)
	vm.Dir = dir
	vm.Stdout = os.Stdout
	vm.Stderr = os.Stderr
	return vm.Run()
}

func main() {
	if err := run(); err != nil {
		fmt.Fprintln(os.Stderr, "DAInet:", err)
		fmt.Println("Press Enter to close.")
		bufio.NewReader(os.Stdin).ReadString('\n')
		os.Exit(1)
	}
}
