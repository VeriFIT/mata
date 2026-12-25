# Runs a compiler once one of the compile slots shared by all builds of the user is free, on CPUs that no measurement
# has claimed with 'scripts/cpu_slots.py' of automata-lib-bench.
use strict;
use warnings;
use Fcntl qw(:flock);
use POSIX ();

# The compiler inherits the lock, which is so released when it exits, however it does.
$^F = 1023;

sub run { exec { $ARGV[0] } @ARGV or die "compile-slot: $ARGV[0]: $!\n" }
sub fail { die "compile-slot: $_[0] (COMPILE_SLOTS=0 builds without the limit)\n" }

my $slots = $ENV{COMPILE_SLOTS} // 0;
$slots =~ /^(0|[1-9][0-9]*)$/ or fail("invalid COMPILE_SLOTS '$slots'");
run() if $slots == 0;

# Not in XDG_RUNTIME_DIR, which not every shell of the user has, nor in the home directory, which machines may share.
my $dir = $ENV{COMPILE_SLOTS_DIR} // "/tmp/compile-slots-$<";
mkdir $dir, 0700 or $!{EEXIST} or fail("$dir: $!");
# Another user may have created the directory, with links to our files in place of the locks.
my @stat = lstat $dir;
-d _ && $stat[4] == $< && !($stat[2] & 022) or fail("$dir: not a private directory of the user");

# Inodes of the lock files of the CPUs, which cpu_slots.py holds while it measures on them.
my $cpu_dir = $ENV{ALB_SLOT_DIR} // '/tmp/alb-cpu-slots';
my %cpu_of = map { /cpu(\d+)\.lock$/ ? ((stat)[1] // -1 => $1) : () } glob "'$cpu_dir'/cpu*.lock";
# CPUs this process may use.
my @allowed = map { /^(\d+)-(\d+)$/ ? ($1 .. $2) : $_ }
	map { /^Cpus_allowed_list:\s*(\S+)/ ? split(/,/, $1) : () } lines('/proc/self/status');
my %sched_setaffinity = (x86_64 => 203, aarch64 => 122);

sub lines { open(my $file, '<', $_[0]) or return; return <$file> }

# The allowed CPUs that are not claimed, or none when there is nothing to avoid. A build which runs inside of a claim
# may only use claimed CPUs, and stays on them. Reading the locks from /proc never blocks a claim, unlike trying them.
sub unclaimed {
	my %claimed = map { /FLOCK\s+ADVISORY\s+WRITE\s+\S+\s+\w+:\w+:(\d+)\s/ && exists $cpu_of{$1} ? ($cpu_of{$1} => 1) : () }
		%cpu_of ? lines('/proc/locks') : ();
	my @free = grep { !$claimed{$_} } @allowed;
	return @free < @allowed ? @free : ();
}

sub pin {
	my $number = $sched_setaffinity{(POSIX::uname())[4]} // return;
	# The kernel reads the mask in words of 8 bytes.
	my $mask = "\0" x (8 * (1 + int($allowed[-1] / 64)));
	vec($mask, $_, 1) = 1 for @_;
	syscall($number, 0, length $mask, $mask);
}

# Only the first in the queue looks for a free slot; the others sleep.
open(my $queue, '>', "$dir/queue") or fail("$dir/queue: $!");
flock($queue, LOCK_EX) or fail("$dir/queue: $!");
while (1) {
	my @free = unclaimed();
	my $usable = @free && @free < $slots ? @free : $slots;
	for my $i (0 .. $usable - 1) {
		open(my $slot, '>', "$dir/$i") or fail("$dir/$i: $!");
		if (flock($slot, LOCK_EX | LOCK_NB)) {
			close($queue);
			pin(@free) if @free;
			run();
		}
	}
	select(undef, undef, undef, 0.02);
}
