// The Go version of the migrations in tests/support/migrations.rs, for
// tests/interop.rs: both versions take turns on one database.
//
//	interop URL DATABASE COUNT OPERATION [STEPS]
//
// COUNT is how many of the migrations are registered.
//
//	interop cli ARGUMENTS
//
// This is the command line tool with all migrations, and the seeders of
// tests/support/program.rs.
package main

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"io"
	"log"
	"net/url"
	"os"
	"strconv"

	"github.com/go-sql-driver/mysql"
	_ "github.com/lib/pq"
	_ "modernc.org/sqlite"

	"github.com/gopackx/go-migration/pkg/cli/app"
	"github.com/gopackx/go-migration/pkg/migrator"
	"github.com/gopackx/go-migration/pkg/schema"
	"github.com/gopackx/go-migration/pkg/schema/grammars"
	"github.com/gopackx/go-migration/pkg/seeder"
)

type migration struct {
	name     string
	up, down func(s *schema.Builder) error
}

func (m migration) Up(s *schema.Builder) error   { return m.up(s) }
func (m migration) Down(s *schema.Builder) error { return m.down(s) }

var migrations = []migration{
	{
		name: "20240101000001_create_users_table",
		up: func(s *schema.Builder) error {
			return s.Create("users", func(bp *schema.Blueprint) {
				bp.ID()
				bp.String("name", 100)
				bp.String("email", 191)
				bp.UniqueIndex("email")
				bp.Index("name")
			})
		},
		down: func(s *schema.Builder) error { return s.DropIfExists("users") },
	},
	{
		name: "20240101000002_create_posts_table",
		up: func(s *schema.Builder) error {
			return s.Create("posts", func(bp *schema.Blueprint) {
				bp.ID()
				bp.BigInteger("user_id").Unsigned()
				bp.String("title", 200)
				bp.Foreign("user_id").References("id").On("users").OnDeleteAction("CASCADE")
			})
		},
		down: func(s *schema.Builder) error { return s.DropIfExists("posts") },
	},
	{
		name: "20240101000003_add_bio_to_users_table",
		up: func(s *schema.Builder) error {
			return s.Alter("users", func(bp *schema.Blueprint) { bp.Text("bio").Nullable() })
		},
		down: func(s *schema.Builder) error {
			return s.Alter("users", func(bp *schema.Blueprint) { bp.DropColumn("bio") })
		},
	},
}

// userSeeder can be undone, and has a tag.
type userSeeder struct{}

func (userSeeder) Run(db *sql.DB) error {
	_, err := db.Exec("INSERT INTO users (name, email) VALUES ('Ann', 'ann@example.com')")
	return err
}

func (userSeeder) Tags() []string { return []string{"base"} }

func (userSeeder) Rollback(db *sql.DB) error {
	_, err := db.Exec("DELETE FROM users")
	return err
}

type postSeeder struct{}

func (postSeeder) Run(db *sql.DB) error {
	_, err := db.Exec("INSERT INTO posts (user_id, title) SELECT id, 'Hello' FROM users")
	return err
}

func (postSeeder) DependsOn() []string { return []string{"UserSeeder"} }

type failingSeeder struct{}

func (failingSeeder) Run(*sql.DB) error { return errors.New("this one always fails") }

func main() {
	log.SetFlags(0)
	if len(os.Args) > 1 && os.Args[1] == "cli" {
		for _, migration := range migrations {
			migrator.AutoRegister(migration.name, migration)
		}
		seeder.AutoRegister("UserSeeder", userSeeder{})
		seeder.AutoRegister("PostSeeder", postSeeder{})
		seeder.AutoRegister("FailingSeeder", failingSeeder{})
		os.Args = append(os.Args[:1], os.Args[2:]...)
		app.Run()
		return
	}
	if len(os.Args) < 5 {
		log.Fatal("usage: interop URL DATABASE COUNT OPERATION [STEPS]")
	}
	db, grammar := open(os.Args[1], os.Args[2])
	defer db.Close()

	options := []migrator.Option{migrator.WithGrammar(grammar)}
	operation := os.Args[4]
	if operation == "try-up" {
		options = append(options, migrator.WithLockTimeout(0))
	}
	m := migrator.New(db, options...)
	for _, migration := range migrations[:number(os.Args[3])] {
		check(m.Register(migration.name, migration))
	}

	switch operation {
	case "up":
		check(m.Up())
	case "try-up":
		// Whether another process has the lock.
		err := m.Up()
		if errors.Is(err, migrator.ErrLockTimeout) {
			fmt.Println("locked")
			return
		}
		check(err)
	case "rollback":
		check(m.Rollback(number(os.Args[5])))
	case "reset":
		check(m.Reset())
	case "refresh":
		check(m.Refresh())
	case "fresh":
		check(m.Fresh())
	case "status":
		status, err := m.Status()
		check(err)
		for _, s := range status {
			at := "-"
			if s.AppliedAt != nil {
				at = s.AppliedAt.Format("2006-01-02 15:04:05")
			}
			fmt.Println(s.Name, s.Applied, s.Batch, at)
		}
	case "lock":
		// Holds the lock until the test closes the input.
		release, err := m.Lock(context.Background())
		check(err)
		fmt.Println("locked")
		_, err = io.Copy(io.Discard, os.Stdin)
		check(err)
		check(release())
	default:
		log.Fatalf("unknown operation %q", operation)
	}
}

// open connects to a database on the server of a URL like that of SQLx. For
// SQLite, the database is the path of the file.
func open(server, database string) (*sql.DB, schema.Grammar) {
	u, err := url.Parse(server)
	check(err)
	password, _ := u.User.Password()
	var driver, dsn string
	var grammar schema.Grammar
	switch u.Scheme {
	case "postgres":
		u.Path = "/" + database
		u.RawQuery = "sslmode=disable"
		driver, dsn, grammar = "postgres", u.String(), grammars.NewPostgresGrammar()
	case "mysql":
		config := mysql.NewConfig()
		config.User, config.Passwd = u.User.Username(), password
		config.Net, config.Addr, config.DBName = "tcp", u.Host, database
		config.ParseTime = true
		driver, dsn, grammar = "mysql", config.FormatDSN(), grammars.NewMySQLGrammar()
	case "sqlite":
		dsn = database + "?_pragma=foreign_keys(1)&_pragma=busy_timeout(5000)"
		driver, grammar = "sqlite", grammars.NewSQLiteGrammar()
	default:
		log.Fatalf("unknown database %q", u.Scheme)
	}
	db, err := sql.Open(driver, dsn)
	check(err)
	if driver == "sqlite" {
		db.SetMaxOpenConns(1)
	}
	return db, grammar
}

func number(text string) int {
	n, err := strconv.Atoi(text)
	check(err)
	return n
}

func check(err error) {
	if err != nil {
		log.Fatal(err)
	}
}
