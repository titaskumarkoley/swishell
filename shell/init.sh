# Swishell's side inside Bash: on a server or in Git Bash. Swishell types this into the shell as one packed line.
# It writes no file and ends with the session. Lines that start with # are left out when packing.
# Needs Bash 4.4 or newer. Below that the last command fails on purpose, and the typed line answers "unsuitable".
if ((BASH_VERSINFO[0]*100+BASH_VERSINFO[1]<404)); then false; else
# Every marker carries the code of this session.
__ft_i=$FT_I; unset FT_I
# Take the typed setup line out of the history.
read -r __ft_a __ft_b <<<"$(HISTTIMEFORMAT= history 1)"
[[ $__ft_b == *133\;X\;* ]] && history -d "$__ft_a"
# Keep the server's own prompt command, also when this runs a second time.
[[ "${PROMPT_COMMAND[*]}" == *__ft_end* ]] || __ft_p=("${PROMPT_COMMAND[@]}"); __ft_n=0; __ft_f=
__ft_c=$'\e[2J\e[H\e]133;C;'$__ft_i$'\a'
# Answer to Swishell: kind, then the text from standard input as base64.
__ft_r() { printf '\e]133;%s;%s;%s\a' "$1" $__ft_i "$(base64 | tr -d '\n')"; }
# Runs before each prompt: result of the last command, folder, branch, Python environment.
__ft_end() {
  local c=$? d=$PWD b= h
  [[ $__ft_f ]] && printf '\e]133;D;%s;%s\a' $__ft_i $c
  __ft_f=1; __ft_n=0
  for h in "${__ft_p[@]}"; do eval "$h"; done
  while [[ $d && ! -e $d/.git ]]; do d=${d%/*}; done
  [[ -f $d/.git/HEAD ]] && read -r b <"$d/.git/HEAD"
  [[ $b == ref:* ]] && b=${b#ref: refs/heads/} || b=${b:0:7}
  printf '%s\n' "$PWD" "$b" "${VIRTUAL_ENV##*/}" "$HOME" | __ft_r P
  PS1='\[\e]133;B;'$__ft_i'\a\] ' PS2='\[\e]133;I;'$__ft_i'\a\]' PS0='${__ft_c:$((__ft_n++ ? 99 : 0))}'
}
# Lookup. G = run a command for live values, T = what Bash's own Tab would offer, then files.
__ft_l() {
  local w f c u COMP_LINE COMP_POINT COMP_WORDS COMP_CWORD COMP_TYPE=9 COMP_KEY=9 COMPREPLY=()
  [[ $1 == G* ]] && { eval "${1:1}" | head -c 200000; return; }
  IFS=$'\37' read -ra w <<<"${1:1}"; w=("${w[@]#=}"); COMP_WORDS=("${w[@]}"); COMP_CWORD=$((${#w[@]}-1)); COMP_LINE="${w[*]}"; COMP_POINT=${#COMP_LINE}; c=${w[0]} u=${w[COMP_CWORD]}
  { if ((COMP_CWORD)); then
      # Files carry a mark (byte 37 octal), so that Swishell can tell them from other values.
      compgen -f -- "$u" | head -200 | while IFS= read -r f; do [[ -d ${f/#~/$HOME} ]] && f+=/; echo $'\37'"$f"; done
      f=$(complete -p -- "$c") || { _completion_loader "$c"; f=$(complete -p -- "$c"); }
      [[ $f =~ ' -F '([^ ]+) ]] && "${BASH_REMATCH[1]}" "$c" "$u" "${w[COMP_CWORD-1]}"
      printf '%s\n' "${COMPREPLY[@]}"
    else compgen -c -- "$u"; fi; } | awk '{k=$0;gsub(/^\037|[\/ ]$/,"",k)} k!=""&&!s[k]++' | head -400
}
# Bound to Ctrl+X Ctrl+F: reads one request up to byte 4. H = history, K = text already typed, G and T = lookup, 2 s at most.
__ft_q() {
  local q o=
  IFS= read -rsd $'\4' -t 3 q || return
  case $q in
  H*) HISTTIMEFORMAT=$'\36' history 500 | __ft_r H;;
  K*) printf %s "$READLINE_LINE" | __ft_r K; READLINE_LINE= READLINE_POINT=0;;
  *) IFS= read -rd '' -t 2 o < <(__ft_l "$q" 2>/dev/null); printf %s "$o" | __ft_r ${q:0:1};;
  esac
}
for f in emacs vi-insert; do bind -m $f -x '"\C-x\C-f":__ft_q'; done; unset f
unset PROMPT_COMMAND; PROMPT_COMMAND=__ft_end
export COLORTERM=truecolor
fi
