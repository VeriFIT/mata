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

# cpu_slots.py holds the lock files of the CPUs in this directory while it measures on them.
my $cpu_dir = $ENV{ALB_SLOT_DIR} // '/tmp/alb-cpu-slots';
# CPUs this process may use.
my @allowed = map { /^(\d+)-(\d+)$/ ? ($1 .. $2) : $_ }
	map { /^Cpus_allowed_list:\s*(\S+)/ ? split(/,/, $1) : () } lines('/proc/self/status');
my %sched_setaffinity = (x86_64 => 203, aarch64 => 122);
# A build inside of a claim, whose CPUs cpu_slots.py lists in ALB_CPUS, may use all of them.
my %own = map { $_ => 1 } split(/,/, $ENV{ALB_CPUS} // '');
my $in_claim = !grep { !$own{$_} } @allowed;

sub lines { open(my $file, '<', $_[0]) or return; return <$file> }

# The allowed CPUs that are not claimed. Reading the locks from /proc never blocks a claim, unlike trying them.
sub unclaimed {
	return @allowed if $in_claim;
	# A first claim creates the lock files, so look for them again each time.
	my %cpu_of = map { /cpu(\d+)\.lock$/ ? ((stat)[1] // -1 => $1) : () } glob "'$cpu_dir'/cpu*.lock" or return @allowed;
	my %claimed = map { /FLOCK\s+ADVISORY\s+WRITE\s+\S+\s+\w+:\w+:(\d+)\s/ && exists $cpu_of{$1} ? ($cpu_of{$1} => 1) : () }
		lines('/proc/locks');
	return grep { !$claimed{$_} } @allowed;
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
	if (@allowed && !@free) {
		# Let others pass meanwhile: the claim may itself wait for a build inside of it.
		flock($queue, LOCK_UN);
		select(undef, undef, undef, 0.5);
		flock($queue, LOCK_EX) or fail("$dir/queue: $!");
		next;
	}
	my $restricted = @free < @allowed;
	my $usable = $restricted && @free < $slots ? @free : $slots;
	for my $i (0 .. $usable - 1) {
		open(my $slot, '>', "$dir/$i") or fail("$dir/$i: $!");
		if (flock($slot, LOCK_EX | LOCK_NB)) {
			close($queue);
			pin(@free) if $restricted;
			run();
		}
	}
	select(undef, undef, undef, 0.02);
}
