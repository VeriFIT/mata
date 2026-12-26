# Runs a compiler once one of the compile slots shared by all builds of the user is free, on CPUs that no measurement
# has claimed with 'scripts/cpu_slots.py' of automata-lib-bench. With '--slots=N' as the first argument, runs any other
# command that keeps N CPUs busy once N slots are free.
use strict;
use warnings;
use Fcntl qw(:flock);
use POSIX ();

# The compiler inherits the lock, which is so released when it exits, however it does.
$^F = 1023;

my $wanted = @ARGV && $ARGV[0] =~ /^--slots=(.*)$/s ? $1 : undef;
if (defined $wanted) {
	shift @ARGV;
	$wanted =~ /^[1-9][0-9]*$/ && @ARGV or die "usage: compile-slot --slots=N COMMAND...\n";
}

sub run {
	if (defined $wanted) {
		$ENV{$_} = $wanted for qw(JOBS CMAKE_BUILD_PARALLEL_LEVEL CTEST_PARALLEL_LEVEL CARGO_BUILD_JOBS);
		# The compilers the command starts run in its slots; waiting for others could block forever.
		$ENV{COMPILE_SLOTS} = 0;
	}
	exec { $ARGV[0] } @ARGV or die "compile-slot: $ARGV[0]: $!\n";
}
sub fail { die "compile-slot: $_[0] (COMPILE_SLOTS=0 builds without the limit)\n" }

my $slots = $ENV{COMPILE_SLOTS} // 0;
$slots =~ /^(0|[1-9][0-9]*)$/ or fail("invalid COMPILE_SLOTS '$slots'");
run() if $slots == 0;
$wanted //= 1;
$wanted <= $slots or fail("$wanted slots wanted, but there are only $slots");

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

# Only the first in the queue looks for free slots; the others sleep.
open(my $queue, '>', "$dir/queue") or fail("$dir/queue: $!");
sub enqueue { flock($queue, LOCK_EX) or fail("$dir/queue: $!") }
sub let_others_pass { flock($queue, LOCK_UN); select(undef, undef, undef, $_[0]); enqueue() }
enqueue();
my %held;
my $since = time;
while (1) {
	my @free = unclaimed();
	my $restricted = @free < @allowed;
	my $usable = $restricted && @free < $slots ? @free : $slots;
	if ($usable < $wanted) {
		# The claim may itself wait for a build inside of it.
		%held = ();
		let_others_pass(0.5);
		$since = time;
		next;
	}
	for my $i (grep { !$held{$_} } 0 .. $usable - 1) {
		open(my $slot, '>', "$dir/$i") or fail("$dir/$i: $!");
		flock($slot, LOCK_EX | LOCK_NB) or next;
		$held{$i} = $slot;
		next if keys %held < $wanted;
		close($queue);
		pin(@free) if $restricted;
		run();
	}
	if ($wanted > 1 && time - $since > 20) {
		# Long commands hold the slots. Do not keep the compilers in the queue waiting for them, too.
		%held = ();
		let_others_pass(20);
		$since = time;
	}
	select(undef, undef, undef, 0.02);
}
