# Security

Process reports include OS process names and PIDs. Programs can change their visible names. Review them before sharing. The observer does not request the command line or environment of descendants.

File observation can expose private paths and hashes. The --diff option can expose old and new file contents, including deleted secrets. Limit the root, exclude sensitive paths and inspect reports before sharing. Use trusted directories. Link checks and metadata rechecks cannot guarantee isolation against concurrent directory replacement. Snapshots are held in memory.

Run only trusted commands. whatdid inherits your privileges, environment and working directory. It provides no isolation. Review child output before sharing logs.

Report vulnerabilities privately through GitHub private vulnerability reporting when enabled. Otherwise request a private contact from a maintainer without posting exploit details. Include affected versions, OS and a minimal redacted reproduction.
