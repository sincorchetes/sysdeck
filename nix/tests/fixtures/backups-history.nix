{ pkgs }:

# What the VM tests of the maintenance and the integrity share: the generator of a tree that changes between
# snapshots, and the script that gives the tool of the custody the terminal it wants.
{
  gen = pkgs.writeText "gen.py" ''
    import os, random, sys
    root, count, seed, first = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4] == "first"
    rng = random.Random(seed)
    def put(n):
        d = os.path.join(root, "d%03d" % (n % 200))
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, "f%06d" % n), "wb") as f:
            f.write(os.urandom(rng.randint(1024, 16384)))
    if first:
        for n in range(count):
            put(n)
    else:
        for n in rng.sample(range(count), count // 10):
            put(n)
        for n in range(count + seed * 1000, count + seed * 1000 + count // 40):
            put(n)
  '';
  # The tool of the custody wants a terminal: `expect` gives it one, reads the recovery key off the
  # screen as a person reads the paper, and types back the two groups that it is asked for. The key
  # goes to /tmp/recovery and is kept out of the log.
  setupExp = pkgs.writeText "setup.exp" ''
    set timeout 240
    log_user 0
    spawn sysdeck-backup-custody setup --owner [lindex $argv 0]
    set key ""
    expect {
      -re {([0-9A-Z]{5}-[0-9A-Z]{5}-[0-9A-Z]{5}-[0-9A-Z]{5}-[0-9A-Z]{5}-[0-9A-Z]{5}-[0-9A-Z]{5}-[0-9A-Z]{5})} {
        set key $expect_out(1,string)
        set f [open /tmp/recovery w]
        puts -nonewline $f $key
        close $f
        exp_continue
      }
      -re {Type group ([0-9]) of the recovery key: } {
        send "[lindex [split $key -] [expr {$expect_out(1,string) - 1}]]\r"
        exp_continue
      }
      eof
    }
    set out $expect_out(buffer)
    if {$key ne ""} { regsub -all $key $out "<recovery key>" out }
    puts $out
    catch wait result
    exit [lindex $result 3]
  '';
}
