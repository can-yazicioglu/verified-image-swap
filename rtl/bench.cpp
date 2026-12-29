// The test bench: a PicoRV32 core with a ROM, a RAM and the registers of a flash controller.
//
//   bench PROGRAM
//
// PROGRAM is an ELF file. A request comes from standard input each time that the power comes on, and it
// says which call of the library the program makes. What the program asks the flash to do goes to
// standard output, and the answer comes from standard input. The answer can be that the power fails.
// Then the core is thrown away in the middle of its work, with its registers and its RAM. The next
// power-on begins with random bits in both, and in the registers of the controller.
#include <unistd.h>

#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <iterator>
#include <random>
#include <utility>
#include <vector>

#include "Vpicorv32.h"
#include "verilated.h"

namespace {

using Words = std::array<uint32_t, 4>;

constexpr uint32_t ROM = 0, ROM_SIZE = 64 << 10;
constexpr uint32_t RAM = 0x20000000, RAM_SIZE = 4 << 10;
constexpr uint32_t REGISTERS = 0x40000000;
constexpr uint64_t MOST_CYCLES = 100'000'000;

// The registers, in the order of `Register` in program/src/main.rs.
enum { COMMAND, SECTOR, UNIT, DATA, STATUS, RESULT, PARAMETERS, LAST = PARAMETERS + 11 };
// What the bench says besides the three commands of the flash.
enum { ENDED = 4, TRAPPED = 5, ENDLESS = 6, TOTALS = 7 };
// What the search answers.
enum { DONE = 0, POWER_FAILS = 1 };

[[noreturn]] void fail(const char* why) {
    std::fprintf(stderr, "bench: %s\n", why);
    std::exit(1);
}

bool read_all(void* to, size_t size) {
    auto* at = static_cast<char*>(to);
    while (size > 0) {
        const ssize_t got = read(STDIN_FILENO, at, size);
        if (got <= 0) return false;
        at += got;
        size -= got;
    }
    return true;
}

void say(const Words& words) {
    if (write(STDOUT_FILENO, words.data(), sizeof words) != sizeof words) fail("nobody listens");
}

// The parts of a 32-bit ELF file that belong into the ROM.
std::vector<uint8_t> load(const char* name) {
    std::ifstream file(name, std::ios::binary);
    const std::vector<char> elf(std::istreambuf_iterator<char>(file), {});
    const auto word = [&](size_t at) {
        uint32_t value = 0;
        if (at + 4 > elf.size()) fail("the program is cut short");
        std::memcpy(&value, &elf[at], 4);
        return value;
    };
    if (elf.size() < 52 || std::memcmp(elf.data(), "\x7f" "ELF\x01\x01", 6) != 0) {
        fail("the program is not a 32-bit ELF file");
    }
    std::vector<uint8_t> rom(ROM_SIZE);
    const uint32_t table = word(28), size = word(42) & 0xffff, count = word(44) & 0xffff;
    for (uint32_t i = 0; i < count; ++i) {
        const uint32_t at = table + i * size;
        const uint32_t from = word(at + 4), to = word(at + 12), length = word(at + 16);
        if (word(at) != 1 || length == 0) continue;
        if (to >= ROM_SIZE || length > ROM_SIZE - to || size_t{from} + length > elf.size()) {
            fail("the program does not fit into the ROM");
        }
        std::memcpy(&rom[to], &elf[from], length);
    }
    return rom;
}

class Bench {
  public:
    explicit Bench(std::vector<uint8_t> rom) : rom_(std::move(rom)), ram_(RAM_SIZE) {}

    // From one power-on to the end of the call or to the power cut.
    void power_on(const std::array<uint32_t, 11>& parameters) {
        ++power_ons_;
        for (auto& word : registers_) word = static_cast<uint32_t>(random_());
        std::copy(parameters.begin(), parameters.end(), &registers_[PARAMETERS]);
        for (auto& byte : ram_) byte = static_cast<uint8_t>(random_());
        VerilatedContext context;
        context.randReset(2);
        context.randSeed(static_cast<int>(random_() >> 1));
        Vpicorv32 core{&context};
        core.resetn = 0;
        on_ = true;
        for (uint64_t cycle = 0; on_; ++cycle, ++cycles_) {
            core.clk = 0;
            core.eval();
            if (cycle == 8) core.resetn = 1;
            core.mem_ready = core.resetn && core.mem_valid;
            if (core.mem_ready) core.mem_rdata = access(core.mem_addr, core.mem_wdata, core.mem_wstrb);
            core.clk = 1;
            core.eval();
            if (cycle > 8 && core.trap) end({TRAPPED, 0, 0, 0});
            if (cycle > MOST_CYCLES) end({ENDLESS, 0, 0, 0});
        }
        core.final();
    }

    void totals() const {
        say({TOTALS, static_cast<uint32_t>(cycles_), static_cast<uint32_t>(cycles_ >> 32), power_ons_});
    }

  private:
    void end(const Words& words) {
        if (!on_) return;
        say(words);
        on_ = false;
    }

    uint32_t access(uint32_t address, uint32_t data, uint32_t lanes) {
        address &= ~3u;
        if (address < ROM_SIZE && lanes == 0) return word(rom_, address - ROM);
        if (address - RAM < RAM_SIZE) return ram(address - RAM, data, lanes);
        const uint32_t which = (address - REGISTERS) / 4;
        if (address < REGISTERS || which >= LAST) fail("an access outside all memories");
        if (lanes == 0) return registers_[which];
        if (lanes != 15 || which == STATUS || which >= PARAMETERS) fail("this cannot be written");
        registers_[which] = data;
        if (which == RESULT) end({ENDED, 0, 0, data});
        if (which == COMMAND) flash();
        return 0;
    }

    static uint32_t word(const std::vector<uint8_t>& memory, uint32_t at) {
        uint32_t value;
        std::memcpy(&value, &memory[at], 4);
        return value;
    }

    uint32_t ram(uint32_t at, uint32_t data, uint32_t lanes) {
        for (int i = 0; i < 4; ++i) {
            if (lanes >> i & 1) ram_[at + i] = static_cast<uint8_t>(data >> 8 * i);
        }
        return word(ram_, at);
    }

    void flash() {
        say({registers_[COMMAND], registers_[SECTOR], registers_[UNIT], registers_[DATA]});
        std::array<uint32_t, 2> answer{};
        if (!read_all(answer.data(), sizeof answer)) fail("no answer for the flash");
        if (answer[0] == POWER_FAILS) {
            on_ = false;
            return;
        }
        registers_[STATUS] = 0;
        registers_[DATA] = answer[1];
    }

    std::vector<uint8_t> rom_, ram_;
    std::array<uint32_t, LAST> registers_{};
    std::mt19937 random_{1};
    uint64_t cycles_ = 0;
    uint32_t power_ons_ = 0;
    bool on_ = false;
};

}  // namespace

int main(int count, char** arguments) {
    if (count != 2) fail("which program?");
    Bench bench(load(arguments[1]));
    std::array<uint32_t, 11> parameters{};
    while (read_all(parameters.data(), sizeof parameters)) {
        if (parameters[0] == 0) {
            bench.totals();
        } else {
            bench.power_on(parameters);
        }
    }
}
