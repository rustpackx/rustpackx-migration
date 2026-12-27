package main

import (
	"bytes"
	"context"
	"database/sql"
	"database/sql/driver"
	"fmt"
	"io"
	"log"
	"strings"
	"time"

	"github.com/gopackx/go-migration/pkg/migrator"
	"github.com/gopackx/go-migration/pkg/schema"
)

const (
	createUsers = "20260101000000_create_users"
	createPosts = "2026_01_02_000000_0001_create_posts"
	addPhone    = "20260103000000_add_phone"
)

type migration struct {
	up, down func(s *schema.Builder) error
}

func (m migration) Up(s *schema.Builder) error   { return m.up(s) }
func (m migration) Down(s *schema.Builder) error { return m.down(s) }

// The migrations of tests/dry_run.rs.
var migrations = map[string]migration{
	createUsers: {
		up: func(s *schema.Builder) error {
			return s.Create("users", func(bp *schema.Blueprint) {
				bp.ID()
				bp.String("name", 100)
				bp.String("email", 191).Unique()
				bp.Index("name")
			})
		},
		down: func(s *schema.Builder) error { return s.Drop("users") },
	},
	createPosts: {
		up: func(s *schema.Builder) error {
			return s.Create("posts", func(bp *schema.Blueprint) {
				bp.ID()
				bp.BigInteger("user_id").Unsigned()
				bp.Foreign("user_id").References("id").On("users").OnDeleteAction("CASCADE")
			})
		},
		down: func(s *schema.Builder) error { return s.DropIfExists("posts") },
	},
	// It asks the database something, which a dry run answers with no.
	addPhone: {
		up: func(s *schema.Builder) error {
			if has, err := s.HasColumn("users", "phone"); err != nil || has {
				return err
			}
			if has, err := s.HasTable("users"); err != nil || has {
				return fmt.Errorf("has = %v, %v", has, err)
			}
			if err := s.Alter("users", func(bp *schema.Blueprint) {
				bp.String("phone", 20).Nullable()
			}); err != nil {
				return err
			}
			return s.RawExec("UPDATE users SET phone = '-'")
		},
		down: func(s *schema.Builder) error {
			return s.Alter("users", func(bp *schema.Blueprint) { bp.DropColumn("phone") })
		},
	},
}

// dryRunCases holds what each operation prints, by case and database. The
// database has the users table in batch 1 and the posts table in batch 2, and a
// view called active_users.
func dryRunCases() map[string]map[string]string {
	cases := map[string]map[string]string{}
	add := func(name, table string, run func(m *migrator.Migrator) error) {
		cases[name] = map[string]string{}
		for database, grammar := range databases {
			var out bytes.Buffer
			m := migrator.New(sql.OpenDB(fakeDatabase{table}), migrator.WithGrammar(grammar),
				migrator.WithTableName(table), migrator.WithDryRun(&out))
			for name, migration := range migrations {
				if err := m.Register(name, migration); err != nil {
					log.Fatal(err)
				}
			}
			if err := run(m); err != nil {
				log.Fatalf("%s on %s: %v", name, database, err)
			}
			cases[name][database] = out.String()
		}
	}
	add("up", "migrations", (*migrator.Migrator).Up)
	add("rollback/0", "migrations", func(m *migrator.Migrator) error { return m.Rollback(0) })
	add("rollback/2", "migrations", func(m *migrator.Migrator) error { return m.Rollback(2) })
	add("reset", "migrations", (*migrator.Migrator).Reset)
	add("refresh", "migrations", (*migrator.Migrator).Refresh)
	add("fresh", "migrations", (*migrator.Migrator).Fresh)
	add("fresh/qualified", "app.migrations", (*migrator.Migrator).Fresh)
	return cases
}

// fakeDatabase answers the queries that a dry run makes, and refuses to run
// anything.
type fakeDatabase struct{ table string }

func (d fakeDatabase) Connect(context.Context) (driver.Conn, error) { return d, nil }
func (d fakeDatabase) Driver() driver.Driver                        { return nil }
func (d fakeDatabase) Prepare(string) (driver.Stmt, error)          { return nil, driver.ErrSkip }
func (d fakeDatabase) Close() error                                 { return nil }
func (d fakeDatabase) Begin() (driver.Tx, error)                    { return nil, driver.ErrSkip }

func (d fakeDatabase) QueryContext(_ context.Context, query string, _ []driver.NamedValue) (driver.Rows, error) {
	now := time.Now()
	posts := []driver.Value{createPosts, 2, now}
	switch {
	case strings.Contains(query, "LOCK(") || strings.Contains(query, "_lock"):
		return &rows{columns: 1, rows: [][]driver.Value{{true}}}, nil
	case strings.Contains(query, "COUNT(*)"):
		return &rows{columns: 1, rows: [][]driver.Value{{1}}}, nil
	case strings.Contains(query, "MAX(batch)"):
		return &rows{columns: 1, rows: [][]driver.Value{{2}}}, nil
	case strings.Contains(query, "WHERE batch ="):
		return &rows{columns: 3, rows: [][]driver.Value{posts}}, nil
	case strings.HasPrefix(query, "SELECT migration"):
		return &rows{columns: 3, rows: [][]driver.Value{{createUsers, 1, now}, posts}}, nil
	case strings.Contains(query, "view"):
		return &rows{columns: 1, rows: [][]driver.Value{{"active_users"}}}, nil
	case strings.Contains(query, "SELECT table") || strings.Contains(query, "SELECT name"):
		tables := [][]driver.Value{{"migrations"}, {"posts"}, {"users"}}
		if d.table != "migrations" {
			tables = tables[1:]
		}
		return &rows{columns: 1, rows: tables}, nil
	}
	return nil, fmt.Errorf("a dry run asked: %s", query)
}

type rows struct {
	columns int
	rows    [][]driver.Value
}

func (r *rows) Columns() []string { return make([]string, r.columns) }
func (r *rows) Close() error      { return nil }

func (r *rows) Next(dest []driver.Value) error {
	if len(r.rows) == 0 {
		return io.EOF
	}
	copy(dest, r.rows[0])
	r.rows = r.rows[1:]
	return nil
}
