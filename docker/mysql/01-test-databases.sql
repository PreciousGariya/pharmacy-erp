-- `cargo test` creates its own databases, such as pharmacy_1 and pharmacy_smoke_race.
GRANT ALL PRIVILEGES ON `pharmacy\_%`.* TO 'pharmacy'@'%';
