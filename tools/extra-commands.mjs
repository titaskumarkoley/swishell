// Commands that the collection does not know, in the same form. Written for Swishell.
//
// Short form: 'name|description', flags with a value as 'name=value|description'. Several names stand apart by commas.
const split = t => { const [n, d] = t.split('|'); const [names, value] = n.split('='); return { name: names.split(','), description: d, value }; };
const flags = (...l) => l.map(split).map(({ value, ...o }) => value ? { ...o, args: value === 'file' ? { name: 'file', template: 'filepaths' } : value === 'folder' ? { name: 'folder', template: 'folders' } : value.includes('/') ? { suggestions: value.split('/') } : { name: value } } : o);
const subs = (...l) => l.map(t => typeof t === 'string' ? (({ value, ...o }) => o)(split(t)) : t);
const sub = (t, more) => ({ ...subs(t)[0], ...more });
const file = { name: 'file', template: 'filepaths', isOptional: true, isVariadic: true };

const units = flags('-u,--unit=unit|Only this service', '-f,--follow|Show new lines as they come', '-n,--lines=count|Number of latest lines', '-e,--pager-end|Jump to the end', '-r,--reverse|Newest first', '-k,--dmesg|Only messages of the kernel',
    '-b,--boot|Since the last start', '-p,--priority=emerg/alert/crit/err/warning/notice/info/debug|Only this severity and worse', '-S,--since=time|From this time, such as "1 hour ago"', '-U,--until=time|Up to this time',
    '-o,--output=short/short-iso/verbose/json/json-pretty/cat|Form of the output', '-x,--catalog|Add explanations', '-g,--grep=pattern|Only lines with this pattern', '-t,--identifier=name|Only this program', '--user|Messages of your own services',
    '--no-pager|Print everything at once', '--disk-usage|Space that the logs take', '--vacuum-size=size|Remove old logs above this size', '--vacuum-time=time|Remove logs older than this');

export default [
    { name: 'cd', description: 'Go to another folder', args: { name: 'folder', template: 'folders' } },
    { name: 'journalctl', description: 'Shows the logs of systemd', options: units },
    {
        name: 'apt-get', description: 'Installs and removes packages', args: { name: 'package', isOptional: true, isVariadic: true },
        options: flags('-y,--yes|Answer every question with yes', '-q,--quiet|Less output', '-s,--simulate|Only show what would happen', '--no-install-recommends|Leave out recommended packages', '--only-upgrade|Do not install new packages'),
        subcommands: subs('update|Refresh the list of packages', 'upgrade|Upgrade all packages', 'install|Install packages', 'remove|Remove packages', 'purge|Remove packages and their settings', 'autoremove|Remove packages that nothing needs', 'dist-upgrade|Upgrade, also with new packages', 'clean|Delete downloaded packages', 'download|Download a package'),
    },
    {
        name: 'ip', description: 'Shows and changes network settings', options: flags('-4|Only IPv4', '-6|Only IPv6', '-br,-brief|One line each', '-c,-color|With colours', '-j,-json|As JSON', '-s,-stats|With statistics'),
        subcommands: subs(sub('address,addr,a|Addresses', { subcommands: subs('show|List', 'add|Add', 'del|Remove') }), sub('link,l|Network devices', { subcommands: subs('show|List', 'set|Change', 'add|Add', 'delete|Remove') }), sub('route,r|Routes', { subcommands: subs('show|List', 'get|Route to an address', 'add|Add', 'del|Remove') }), 'neigh,n|Neighbours', 'rule|Routing rules', 'netns|Network namespaces'),
    },
    { name: 'ss', description: 'Shows open sockets', options: flags('-t,--tcp|TCP', '-u,--udp|UDP', '-l,--listening|Only waiting ones', '-n,--numeric|Numbers, not names', '-p,--processes|With the program', '-a,--all|All sockets', '-s,--summary|Summary', '-4,--ipv4|Only IPv4', '-6,--ipv6|Only IPv6') },
    {
        name: 'uv', description: 'Python packages and projects', options: flags('-q,--quiet|Less output', '-v,--verbose|More output', '--offline|Without the network', '--project=folder|Folder of the project', '-V,--version|Show the version'),
        subcommands: subs(sub('run|Run a command or script', { args: { name: 'command', isCommand: true, isVariadic: true }, options: flags('--with=package|With this package as well', '-p,--python=version|Python version', '--no-sync|Do not update the environment') }),
            sub('add|Add packages to the project', { options: flags('--dev|For development only', '--optional=group|To this group') }), 'remove|Remove packages from the project', 'sync|Bring the environment up to date', 'lock|Update the lock file', 'init|Create a project', 'tree|Show what needs what', 'build|Build the project', 'publish|Upload to an index',
            sub('venv|Create a virtual environment', { options: flags('-p,--python=version|Python version', '--seed|With pip') }), sub('pip|Work like pip', { subcommands: subs('install|Install packages', 'uninstall|Remove packages', 'list|List packages', 'freeze|List packages with versions', 'compile|Write a requirements file', 'sync|Match a requirements file') }),
            sub('python|Manage Python versions', { subcommands: subs('install|Install a version', 'list|List versions', 'pin|Use a version here', 'find|Search for a version', 'uninstall|Remove a version') }), sub('tool|Programs from packages', { subcommands: subs('install|Install a program', 'run|Run a program', 'list|List programs', 'upgrade|Upgrade programs', 'uninstall|Remove a program') }), sub('cache|Manage the cache', { subcommands: subs('clean|Delete everything', 'prune|Delete what is not needed', 'dir|Show the folder') }), sub('self|Manage uv itself', { subcommands: subs('update|Install the latest version') })),
    },
    {
        name: 'winget', description: 'Installs programs on Windows', options: flags('--info|Show details about winget', '-v,--version|Show the version', '-?,--help|Show help'),
        subcommands: subs(...['install,add|Install a program', 'upgrade,update|Upgrade programs', 'uninstall,remove|Remove a program', 'show|Show details of a program', 'search,find|Search for a program', 'list,ls|List installed programs'].map(t => sub(t, { args: { name: 'program', isOptional: true }, options: flags('--id=id|By its id', '-e,--exact|Exact match only', '-s,--source=winget/msstore|Where to look', '-v,--version=version|This version', '--all|All programs', '-h,--silent|Without windows', '--accept-package-agreements|Accept the licenses', '--accept-source-agreements|Accept the terms of the source') })),
            'source|Manage sources', sub('export|Write a list of installed programs', { options: flags('-o,--output=file|To this file') }), sub('import|Install all programs of a list', { options: flags('-i,--import-file=file|From this file') }), 'pin|Keep programs from upgrading', 'settings|Open the settings'),
    },
    {
        name: 'wsl', description: 'Runs Linux on Windows', args: { name: 'command', isCommand: true, isOptional: true, isVariadic: true },
        options: flags('-d,--distribution=name|Use this distribution', '-u,--user=name|Sign in as this user', '--cd=folder|Start in this folder', '-l,--list|List distributions', '-v,--verbose|With state and version', '-o,--online|Those that can be installed', '--install|Install a distribution', '--shutdown|Stop everything', '-t,--terminate=name|Stop this distribution',
            '-s,--set-default=name|Make this the default', '--set-version=name|Change its WSL version', '--export=name|Save a distribution to a file', '--import=name|Load a distribution from a file', '--unregister=name|Delete a distribution and its files', '--status|Show the state', '--update|Update WSL'),
    },
    {
        name: 'openssl', description: 'Keys, certificates and encryption',
        subcommands: subs(sub('req|Requests for certificates', { options: flags('-new|New request', '-x509|Certificate instead of a request', '-newkey=rsa:2048/rsa:4096/ec|With a new key', '-nodes|Key without a password', '-keyout=file|Write the key here', '-out=file|Write the result here', '-days=days|Valid for this long', '-subj=name|Name of the owner', '-in=file|Read this request', '-noout|Do not print the request', '-text|Print as text'), parserDirectives: { flagsArePosixNoncompliant: true } }),
            sub('x509|Shows and signs certificates', { options: flags('-in=file|Read this certificate', '-noout|Do not print the certificate', '-text|Print as text', '-dates|Print from when to when it is valid', '-subject|Print the owner', '-issuer|Print who signed it', '-fingerprint|Print the fingerprint', '-out=file|Write here'), parserDirectives: { flagsArePosixNoncompliant: true } }),
            sub('s_client|Connects to a server', { options: flags('-connect=address:port|Address of the server', '-servername=name|Name of the site', '-showcerts|Print all certificates'), parserDirectives: { flagsArePosixNoncompliant: true } }), 'rand|Random bytes', 'genrsa|New RSA key', 'rsa|RSA keys', 'pkcs12|Files with key and certificate', 'dgst|Checksums', 'enc|Encrypt and decrypt', 'verify|Check a certificate', 'version|Show the version'),
    },
    {
        name: 'swishell', description: 'Fast terminal for Windows', args: { name: 'folder', template: 'folders', isOptional: true },
        options: flags('--version|Show the version', '--help|Show help', '--install|Install for this user', '--uninstall|Remove from this PC'),
    },
];
